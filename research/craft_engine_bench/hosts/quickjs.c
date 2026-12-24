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

/* Embeds QuickJS the way an app would: bytecode in, one context, called synchronously.
 * Usage: quickjs_host <label> <script.js> [fixtures dir] */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "quickjs.h"

static const char *fixtures;

static double now_ms(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

static char *read_file(const char *path, size_t *n) {
  FILE *f = fopen(path, "rb");
  if (!f) {
    perror(path);
    exit(1);
  }
  fseek(f, 0, SEEK_END);
  *n = ftell(f);
  rewind(f);
  char *b = malloc(*n + 1);
  if (fread(b, 1, *n, f) != *n) exit(1);
  b[*n] = 0;
  fclose(f);
  return b;
}

static JSValue js_now(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
  return JS_NewFloat64(c, now_ms());
}
static JSValue js_noop(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) { return JS_UNDEFINED; }
static JSValue js_print(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
  const char *s = JS_ToCString(c, argv[0]);
  puts(s);
  JS_FreeCString(c, s);
  return JS_UNDEFINED;
}
static JSValue js_fixture(JSContext *c, JSValueConst self, int argc, JSValueConst *argv) {
  char path[1024];
  size_t n;
  const char *s = JS_ToCString(c, argv[0]);
  snprintf(path, sizeof path, "%s/%s.bin", fixtures, s);
  JS_FreeCString(c, s);
  char *b = read_file(path, &n);
  JSValue v = JS_NewArrayBufferCopy(c, (uint8_t *)b, n);
  free(b);
  return v;
}

static JSContext *context(const char *label) {
  JSRuntime *rt = JS_NewRuntime();
  JS_SetMaxStackSize(rt, 4 << 20);
  JSContext *c = JS_NewContext(rt);
  JSValue g = JS_GetGlobalObject(c);
  JS_SetPropertyStr(c, g, "self", JS_DupValue(c, g));
  JS_SetPropertyStr(c, g, "craftLabel", JS_NewString(c, label));
  JS_SetPropertyStr(c, g, "craftNow", JS_NewCFunction(c, js_now, "craftNow", 0));
  JS_SetPropertyStr(c, g, "craftNoop", JS_NewCFunction(c, js_noop, "craftNoop", 2));
  JS_SetPropertyStr(c, g, "craftPrint", JS_NewCFunction(c, js_print, "craftPrint", 1));
  JS_SetPropertyStr(c, g, "craftFixture", JS_NewCFunction(c, js_fixture, "craftFixture", 1));
  JS_FreeValue(c, g);
  return c;
}

static void check(JSContext *c, JSValue v) {
  if (JS_IsException(v)) {
    JSValue e = JS_GetException(c);
    const char *s = JS_ToCString(c, e);
    fprintf(stderr, "%s\n", s);
    exit(1);
  }
}

int main(int argc, char **argv) {
  size_t n, bn;
  char *src = read_file(argv[2], &n);
  fixtures = argc > 3 ? argv[3] : ".";
  JSContext *cc = context(argv[1]);
  JSValue f = JS_Eval(cc, src, n, argv[2], JS_EVAL_TYPE_GLOBAL | JS_EVAL_FLAG_COMPILE_ONLY);
  check(cc, f);
  uint8_t *bytecode = JS_WriteObject(cc, &bn, f, JS_WRITE_OBJ_BYTECODE);

  double t0 = now_ms();
  JSContext *c = context(argv[1]);
  double t1 = now_ms();
  JSValue fn = JS_ReadObject(c, bytecode, bn, JS_READ_OBJ_BYTECODE);
  check(c, fn);
  double t2 = now_ms();
  fprintf(stderr, "# %s: runtime+context %.2f ms, bytecode load %.2f ms, bytecode %zu bytes\n", argv[1], t1 - t0,
          t2 - t1, bn);
  JSValue r = JS_EvalFunction(c, fn);
  check(c, r);

  /* Cost of one crossing in each direction. */
  const char *loop =
      "(function(n){const f=craftNoop;let t=craftNow();for(let i=0;i<n;i++);const e=craftNow()-t;t=craftNow();"
      "for(let i=0;i<n;i++)f(i,1);return (craftNow()-t-e)*1e6/n})";
  JSValue lf = JS_Eval(c, loop, strlen(loop), "x", JS_EVAL_TYPE_GLOBAL);
  JSValue arg = JS_NewInt32(c, 2000000);
  double out;
  JSValue res = JS_Call(c, lf, JS_UNDEFINED, 1, &arg);
  JS_ToFloat64(c, &out, res);
  const char *id = "(function(a){return a})";
  JSValue idf = JS_Eval(c, id, strlen(id), "x", JS_EVAL_TYPE_GLOBAL);
  double t = now_ms();
  for (int i = 0; i < 2000000; i++) JS_FreeValue(c, JS_Call(c, idf, JS_UNDEFINED, 1, &arg));
  fprintf(stderr, "# crossing: js->c %.0f ns, c->js %.0f ns\n", out, (now_ms() - t) * 1e6 / 2000000);
  return 0;
}
