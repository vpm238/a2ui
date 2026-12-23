/*
 * Copyright 2024 Google LLC
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     https://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

// Craft bench engine, Kotlin port of ../js/engine.mjs. Common code only, so the
// same file builds for the JVM (Android), Kotlin/Native (Apple) and Wasm.
package craft

sealed class Expr
class Lit(val v: Any?) : Expr()
class DataPath(val path: Array<String>) : Expr()
class ScopePath(val depth: Int, val path: Array<String>) : Expr()
class Media(val f: Int) : Expr()
class Bin(val op: Int, val l: Expr, val r: Expr) : Expr()
class Cond(val c: Expr, val a: Expr, val b: Expr) : Expr()
class Concat(val parts: Array<Expr>) : Expr()
class Arg(val name: String) : Expr()

sealed class TNode
class Atom(val type: String, val keys: Array<String>, val exprs: Array<Expr>, val children: Array<TNode>) : TNode()
class Use(val index: Int, val keys: Array<String>, val exprs: Array<Expr>) : TNode()
class When(val c: Expr, val a: TNode, val b: TNode?) : TNode()
class Each(val list: Expr, val body: TNode) : TNode()

class Node(val source: Atom, val values: Array<Any?>, val children: List<Node>) {
  var id = 0
}

class Reader(private val b: ByteArray) {
  private var p = 0
  private val strings: Array<String> = Array(varint()) {
    val n = varint()
    p += n
    b.decodeToString(p - n, p)
  }

  fun u8(): Int = b[p++].toInt() and 255

  fun varint(): Int {
    var r = 0
    var shift = 0
    while (true) {
      val x = u8()
      r = r or ((x and 127) shl shift)
      if (x < 128) return r
      shift += 7
    }
  }

  fun str(): String = strings[varint()]

  fun value(tag: Int): Any? = when (tag) {
    0 -> null
    1 -> false
    2 -> true
    3 -> {
      val z = varint()
      if (z and 1 == 0) (z / 2).toLong() else -((z + 1) / 2).toLong()
    }
    4 -> str()
    5 -> {
      var bits = 0L
      for (i in 0 until 8) bits = bits or (u8().toLong() shl (8 * i))
      Double.fromBits(bits)
    }
    13 -> List(varint()) { value(u8()) }
    14 -> {
      val n = varint()
      HashMap<String, Any?>(n * 2).also { m -> repeat(n) { val k = str(); m[k] = value(u8()) } }
    }
    else -> error("bad value tag $tag")
  }

  private fun path(): Array<String> = Array(varint()) { str() }

  fun expr(): Expr {
    val tag = u8()
    return when (tag) {
      6 -> DataPath(path())
      7 -> { val d = varint(); ScopePath(d, path()) }
      8 -> Media(u8())
      9 -> { val op = u8(); val l = expr(); Bin(op, l, expr()) }
      10 -> { val c = expr(); val a = expr(); Cond(c, a, expr()) }
      11 -> Concat(Array(varint()) { expr() })
      12 -> Arg(str())
      else -> Lit(value(tag))
    }
  }

  private fun props(): Pair<Array<String>, Array<Expr>> {
    val n = varint()
    val keys = Array(n) { "" }
    return keys to Array(n) { keys[it] = str(); expr() }
  }

  fun node(): TNode {
    val tag = u8()
    return when (tag) {
      0 -> {
        val type = str()
        val (keys, exprs) = props()
        Atom(type, keys, exprs, Array(varint()) { node() })
      }
      1 -> { val i = varint(); val (keys, exprs) = props(); Use(i, keys, exprs) }
      2 -> { val c = expr(); val a = node(); When(c, a, if (u8() == 1) node() else null) }
      3 -> { val l = expr(); Each(l, node()) }
      else -> error("bad node tag $tag")
    }
  }
}

class Commands {
  var b = ByteArray(1 shl 16)
  var n = 0
  var count = 0

  fun reset() { n = 0; count = 0 }
  private fun room(k: Int) { if (n + k > b.size) b = b.copyOf(maxOf(b.size * 2, n + k)) }
  fun u8(v: Int) { room(1); b[n++] = v.toByte() }
  fun varint(value: Long) {
    var v = value
    room(10)
    while (v > 127) { b[n++] = ((v and 127) or 128).toByte(); v = v shr 7 }
    b[n++] = v.toByte()
  }
  fun str(s: String) {
    val len = s.length
    varint(len.toLong())
    room(len)
    for (i in 0 until len) b[n++] = s[i].code.toByte()
  }
  private fun integer(i: Long) { u8(3); varint(if (i >= 0) i * 2 else -i * 2 - 1) }
  fun value(v: Any?) {
    when (v) {
      null -> u8(0)
      is Boolean -> u8(if (v) 2 else 1)
      is String -> { u8(4); str(v) }
      is Long -> integer(v)
      is Double -> {
        val i = v.toLong()
        if (i.toDouble() == v) return integer(i)
        u8(5)
        val bits = v.toRawBits()
        for (k in 0 until 8) u8((bits shr (8 * k)).toInt() and 255)
      }
      else -> error("not a property value")
    }
  }
}

private fun truthy(v: Any?): Boolean = when (v) {
  null -> false
  is Boolean -> v
  is Long -> v != 0L
  is Double -> v != 0.0
  else -> true
}

private fun same(a: Any?, b: Any?): Boolean =
  if (a is Number && b is Number) a.toDouble() == b.toDouble() else a == b

private fun lookup(root: Any?, path: Array<String>): Any? {
  var v = root
  for (s in path) v = (v as? Map<*, *> ?: return null)[s]
  return v
}

class CraftEngine(template: ByteArray, dataBytes: ByteArray) {
  private val templates: Array<TNode>
  private val data: Any?
  private var media: Array<Any?> = arrayOf(390L, 844L, "phone", 3L, false)
  val cmd = Commands()
  private var root: Node? = null
  private var nextId = 1
  private val scope = ArrayList<Any?>()

  init {
    val r = Reader(template)
    templates = Array(r.varint()) { r.str(); r.node() }
    val d = Reader(dataBytes)
    data = d.value(d.u8())
  }

  fun setMedia(w: Long, h: Long, type: String, density: Long, dark: Boolean) {
    media = arrayOf(w, h, type, density, dark)
  }

  @Suppress("UNCHECKED_CAST")
  fun setItem(i: Int, key: String, value: Any?) {
    (((data as Map<String, Any?>)["items"] as List<Any?>)[i] as MutableMap<String, Any?>)[key] = value
  }

  fun reset() { root = null; nextId = 1 }

  fun render(): Int {
    cmd.reset()
    val out = ArrayList<Node>(1)
    expand(templates[0], emptyMap(), out)
    val next = out[0]
    val prev = root
    if (prev == null) { create(next); insert(0, 0, next.id) } else patch(prev, next)
    root = next
    return cmd.n
  }

  private fun eval(e: Expr, args: Map<String, Any?>): Any? = when (e) {
    is Lit -> e.v
    is DataPath -> lookup(data, e.path)
    is ScopePath -> lookup(scope[scope.size - 1 - e.depth], e.path)
    is Media -> media[e.f]
    is Bin -> binary(e, args)
    is Cond -> if (truthy(eval(e.c, args))) eval(e.a, args) else eval(e.b, args)
    is Concat -> {
      val s = StringBuilder()
      for (p in e.parts) s.append(eval(p, args).toString())
      s.toString()
    }
    is Arg -> args[e.name]
  }

  private fun binary(e: Bin, args: Map<String, Any?>): Any {
    val l = eval(e.l, args)
    if (e.op == 10) return truthy(l) && truthy(eval(e.r, args))
    if (e.op == 11) return truthy(l) || truthy(eval(e.r, args))
    val r = eval(e.r, args)
    if (e.op == 8) return same(l, r)
    if (e.op == 9) return !same(l, r)
    val a = (l as Number).toDouble()
    val b = (r as Number).toDouble()
    return when (e.op) {
      0 -> a + b
      1 -> a - b
      2 -> a * b
      3 -> a / b
      4 -> a < b
      5 -> a <= b
      6 -> a > b
      else -> a >= b
    }
  }

  private fun expand(n: TNode, args: Map<String, Any?>, out: ArrayList<Node>) {
    when (n) {
      is Atom -> {
        val values = Array(n.exprs.size) { eval(n.exprs[it], args) }
        val children = ArrayList<Node>(n.children.size)
        for (c in n.children) expand(c, args, children)
        out.add(Node(n, values, children))
      }
      is Use -> {
        val inner = HashMap<String, Any?>(n.keys.size * 2)
        for (i in n.keys.indices) inner[n.keys[i]] = eval(n.exprs[i], args)
        expand(templates[n.index], inner, out)
      }
      is When -> if (truthy(eval(n.c, args))) expand(n.a, args, out) else if (n.b != null) expand(n.b, args, out)
      is Each -> (eval(n.list, args) as? List<*>)?.forEach {
        scope.add(it)
        expand(n.body, args, out)
        scope.removeAt(scope.size - 1)
      }
    }
  }

  private fun create(n: Node) {
    n.id = nextId++
    cmd.u8(1); cmd.varint(n.id.toLong()); cmd.str(n.source.type); cmd.count++
    for (i in n.values.indices) set(n.id, n.source.keys[i], n.values[i])
    for (i in n.children.indices) { create(n.children[i]); insert(n.id, i, n.children[i].id) }
  }
  private fun set(id: Int, key: String, v: Any?) {
    cmd.u8(2); cmd.varint(id.toLong()); cmd.str(key); cmd.value(v); cmd.count++
  }
  private fun insert(parent: Int, index: Int, id: Int) {
    cmd.u8(3); cmd.varint(parent.toLong()); cmd.varint(index.toLong()); cmd.varint(id.toLong()); cmd.count++
  }
  private fun remove(parent: Int, index: Int) {
    cmd.u8(4); cmd.varint(parent.toLong()); cmd.varint(index.toLong()); cmd.count++
  }

  private fun patch(prev: Node, next: Node) {
    next.id = prev.id
    val identical = prev.source === next.source
    for (i in next.values.indices)
      if (!identical || !same(prev.values[i], next.values[i])) set(next.id, next.source.keys[i], next.values[i])
    val a = prev.children
    val b = next.children
    val common = minOf(a.size, b.size)
    for (i in 0 until common) {
      if (a[i].source.type == b[i].source.type) patch(a[i], b[i])
      else { remove(next.id, i); create(b[i]); insert(next.id, i, b[i].id) }
    }
    for (i in a.size - 1 downTo common) remove(next.id, i)
    for (i in common until b.size) { create(b[i]); insert(next.id, i, b[i].id) }
  }

  fun hash(): UInt {
    var h = 0x811c9dc5u
    for (i in 0 until cmd.n) h = (h xor cmd.b[i].toUByte().toUInt()) * 0x01000193u
    return h
  }
}

private fun measure(now: () -> Double, ms: Double, body: () -> Unit): Double {
  val warm = now() + ms / 2
  while (now() < warm) body()
  val samples = ArrayList<Double>()
  val end = now() + ms
  while (now() < end) {
    val t = now()
    body()
    samples.add((now() - t) * 1000)
  }
  samples.sort()
  return samples[samples.size / 2]
}

fun runBench(label: String, load: (String) -> ByteArray, now: () -> Double, emit: (String) -> Unit) {
  val template = load("template")
  for (size in listOf("small", "large")) {
    val data = load("data_$size")
    val t0 = now()
    val e = CraftEngine(template, data)
    e.render()
    val times = mutableListOf((now() - t0) * 1000)
    val ops = mutableListOf(e.cmd.count)
    val hashes = mutableListOf(e.hash())
    fun record() { e.render(); ops.add(e.cmd.count); hashes.add(e.hash()) }
    e.setItem(3, "likes", 999L)
    record()
    e.setMedia(840, 1200, "tablet", 2, true)
    record()
    times.add(measure(now, 600.0) { CraftEngine(template, data) })
    e.setMedia(390, 844, "phone", 3, false)
    times.add(measure(now, 600.0) { e.reset(); e.render() })
    var k = 0L
    times.add(measure(now, 600.0) { e.setItem(3, "likes", k++); e.render() })
    var wide = false
    times.add(measure(now, 600.0) {
      wide = !wide
      if (wide) e.setMedia(840, 1200, "tablet", 2, true) else e.setMedia(390, 844, "phone", 3, false)
      e.render()
    })
    val f = times.joinToString(",") { ((it * 10).toLong() / 10.0).toString() }
    emit("$label,$size,$f,${ops.joinToString("/")},${hashes.joinToString("/") { it.toString(16) }}")
  }
}
