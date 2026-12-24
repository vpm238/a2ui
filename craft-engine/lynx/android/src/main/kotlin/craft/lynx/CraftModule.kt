// Copyright 2024 Google LLC
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     https://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

package craft.lynx

import android.content.Context
import com.lynx.jsbridge.LynxMethod
import com.lynx.jsbridge.LynxModule
import com.lynx.react.bridge.Callback
import org.json.JSONObject
import uniffi.craft.CraftEngine
import uniffi.craft.CraftException
import uniffi.craft.CraftSurface

/**
 * Gives a Lynx app the Craft engine. Register it as `CraftModule`; src/engine.js calls it.
 *
 * Each Lynx view gets a module. They share one engine if you register the module with it:
 * `registerModule("CraftModule", CraftModule::class.java, engine)`. That is also the way to give
 * templates functions written in Kotlin.
 *
 * Every method answers through its callback, with `{"ok": …}` or `{"failed": "why"}` as text.
 */
class CraftModule(context: Context, param: Any?) : LynxModule(context, param) {
  constructor(context: Context) : this(context, null)

  private val engine = param as? CraftEngine ?: CraftEngine()
  private val ownsEngine = param !is CraftEngine
  private val surfaces = HashMap<Int, CraftSurface>()

  @LynxMethod
  fun setBuildingBlocks(library: String, widgets: String, callback: Callback) =
    answer(callback) { engine.setBuildingBlocks(library, widgets) }

  @LynxMethod
  fun trustLibrary(library: String, callback: Callback) =
    answer(callback) { engine.trustLibrary(library) }

  @LynxMethod
  fun limitLibrary(library: String, permissions: String, callback: Callback) =
    answer(callback) { engine.limitLibrary(library, permissions) }

  @LynxMethod
  fun addSource(library: String, source: String, callback: Callback) =
    answer(callback) { engine.addSource(library, source) }

  @LynxMethod
  fun open(id: Int, library: String, widget: String, callback: Callback) =
    answer(callback) { surfaces[id] = engine.open(library, widget) }

  @LynxMethod
  fun dispose(id: Int, callback: Callback) = answer(callback) { surfaces.remove(id)?.close() }

  @LynxMethod
  fun reload(id: Int, callback: Callback) = answer(callback) { surface(id).reload(engine) }

  @LynxMethod
  fun setArguments(id: Int, arguments: String, callback: Callback) =
    answer(callback) { surface(id).setArguments(arguments) }

  @LynxMethod
  fun setData(id: Int, data: String, callback: Callback) =
    answer(callback) { surface(id).setData(data) }

  @LynxMethod
  fun setMedia(
    id: Int, width: Double, height: Double, platform: String, reducedMotion: Boolean,
    callback: Callback,
  ) = answer(callback) { surface(id).setMedia(width, height, platform, reducedMotion).toString() }

  @LynxMethod
  fun render(id: Int, callback: Callback) = answer(callback) { surface(id).render() }

  @LynxMethod
  fun fire(id: Int, handler: Int, arguments: String, callback: Callback) =
    answer(callback) { surface(id).fire(handler.toUInt(), arguments) }

  @LynxMethod
  fun build(id: Int, builder: Int, key: String, item: String, callback: Callback) =
    answer(callback) { surface(id).build(builder.toUInt(), key, item) }

  @LynxMethod
  fun release(id: Int, builder: Int, key: String, callback: Callback) =
    answer(callback) { surface(id).release(builder.toUInt(), key) }

  /** Lynx calls this when the view goes, which can be on another thread. */
  override fun destroy() {
    synchronized(surfaces) {
      surfaces.values.forEach { it.close() }
      surfaces.clear()
      if (ownsEngine) engine.close()
    }
    super.destroy()
  }

  private fun surface(id: Int) =
    surfaces[id] ?: throw CraftException.Failed("Surface $id is not open")

  /** What [body] gives is JSON already, or nothing. */
  private fun answer(callback: Callback, body: () -> Any?) {
    val reply = try {
      val result = synchronized(surfaces) { body() }
      """{"ok":${result as? String ?: "null"}}"""
    } catch (e: CraftException.Failed) {
      JSONObject(mapOf("failed" to e.reason)).toString()
    } catch (e: IllegalStateException) {
      // The view is gone, and the engine with it.
      JSONObject(mapOf("failed" to (e.message ?: "It is closed"))).toString()
    }
    callback.invoke(reply)
  }
}
