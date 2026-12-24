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

import android.app.Activity
import android.app.Application
import android.os.Bundle
import com.lynx.service.log.LynxLogService
import com.lynx.tasm.LynxEnv
import com.lynx.tasm.LynxViewBuilder
import com.lynx.tasm.behavior.Behavior
import com.lynx.tasm.behavior.LynxContext
import com.lynx.tasm.provider.AbsTemplateProvider
import com.lynx.tasm.service.LynxServiceCenter
import com.lynx.xelement.input.LynxUIInput
import com.lynx.xelement.input.LynxUIInputShadowNode
import com.lynx.xelement.svg.BehaviorGenerator
import java.io.IOException
import kotlin.concurrent.thread
import uniffi.craft.CraftEngine

/** Starts Lynx, and registers the Craft engine for all its views. */
class SampleApplication : Application() {
  override fun onCreate() {
    super.onCreate()
    LynxServiceCenter.inst().registerService(LynxLogService)
    LynxEnv.inst().init(this, null, null, null)
    LynxEnv.inst().registerModule("CraftModule", CraftModule::class.java, CraftEngine())
  }
}

/** Shows the sample app of ../example. */
class MainActivity : Activity() {
  override fun onCreate(state: Bundle?) {
    super.onCreate(state)
    val builder = LynxViewBuilder()
    builder.addBehaviors(BehaviorGenerator.getBehaviors()) // <svg>
    builder.addBehavior(object : Behavior("input") {
      override fun createUI(context: LynxContext) = LynxUIInput(context)

      override fun createShadowNode() = LynxUIInputShadowNode()
    })
    builder.setTemplateProvider(AssetProvider())
    val view = builder.build(this)
    setContentView(view)
    view.renderTemplateUrl("main.lynx.bundle", "")
  }

  private inner class AssetProvider : AbsTemplateProvider() {
    override fun loadTemplate(url: String, callback: Callback) {
      thread {
        try {
          callback.onSuccess(assets.open(url).use { it.readBytes() })
        } catch (e: IOException) {
          callback.onFailed(e.message)
        }
      }
    }
  }
}
