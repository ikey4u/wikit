package com.zhqli.wikit

import android.app.Application
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.activity.ComponentActivity
import android.webkit.WebView
import androidx.core.view.allViews
import java.util.concurrent.atomic.AtomicReference
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Rule
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class LookupTest {
    @get:Rule val compose = createAndroidComposeRule<ComponentActivity>()

    @Test fun playPronunciationsFromEntry() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val root = java.nio.file.Files.createTempDirectory(context.cacheDir.toPath(), "audio-").toFile()
        try {
            val paths = org.json.JSONArray()
            for (name in listOf("Voices.mdx", "Voices.mdd", "voices/Hello UK.wav")) {
                val file = File(root, File(name).name)
                instrumentation.context.assets.open("audio/$name").use { input -> file.outputStream().use(input::copyTo) }
                paths.put(file.path)
            }
            val imported = DictionaryService.call(root, "importFiles", "paths" to paths)
            val books = mutableListOf(imported.rows("dictionaries").single { it.getString("name") == "Voices" } to "data:")
            val url = InstrumentationRegistry.getArguments().getString("wikitAudioServer")
            if (url != null) {
                val live = DictionaryService.call(root, "addSource", "source" to url)
                books.add(live.rows("dictionaries").single { !it.isNull("server") && it.getString("name") == "Voices" } to "http")
            }
            lateinit var reader: ReaderModel
            compose.runOnUiThread { reader = ReaderModel(context.applicationContext as Application, root) }
            compose.setContent { Reader(reader) }
            compose.waitUntil(90000) { !reader.busy }
            for ((book, scheme) in books) {
                compose.onNodeWithText("词库").performClick()
                val id = book.getString("id")
                compose.onNodeWithTag("dictionary-details-$id").performClick()
                compose.waitUntil(30000) { !reader.busy && reader.dictionaryDetails?.optString("id") == id }
                compose.onNodeWithText(if (scheme == "data:") "本机文件" else "在线服务器").assertIsDisplayed()
                if (scheme == "data:") compose.onAllNodesWithText("Voices.mdx").assertCountEquals(1)
                compose.onNodeWithText(if (scheme == "data:") "移除词典" else "移除服务器").performClick()
                compose.onNodeWithText("取消").performClick()
                compose.onNodeWithText("返回词库").assertIsDisplayed()
                compose.runOnUiThread { reader.search(book.getString("id"), "hello") }
                compose.waitUntil(90000) { !reader.busy && reader.entry?.optString("dictionary") == book.getString("id") }
                for (id in listOf("packed", "loose")) {
                    tapWebLink("document.querySelector('#$id')", scheme)
                    val ended = AtomicReference(false)
                    compose.waitUntil(45000) {
                        compose.runOnUiThread {
                            compose.activity.window.decorView.allViews.filterIsInstance<WebView>().firstOrNull()?.evaluateJavascript("""
                                Array.from(document.querySelectorAll('audio')).some(a =>
                                    a.currentSrc === document.getElementById('$id').href &&
                                    a.ended && !a.error && a.duration > 0.15 && a.currentTime >= a.duration - 0.05)
                            """.trimIndent()) { ended.set(it == "true") }
                        }
                        ended.get()
                    }
                    android.util.Log.i("WikitAudio", "$scheme $id completed")
                }
            }
            compose.runOnUiThread { reader.page = "Preview" }
            compose.onNodeWithText("刷新").performClick()
            assertWebContent("document.body.innerText", "greeting")
            captureReviewState("dictionary-preview")
        } finally { root.deleteRecursively() }
    }

    @Test fun previewsLocalHtmlAndShowsMissingPronunciation() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val root = java.nio.file.Files.createTempDirectory(context.cacheDir.toPath(), "review-").toFile()
        try {
            val file = File(root, "Voices.mdx")
            instrumentation.context.assets.open("audio/Voices.mdx").use { input ->
                file.outputStream().use(input::copyTo)
            }
            val snapshot = DictionaryService.call(root, "importFiles", "paths" to org.json.JSONArray().put(file.path))
            val id = snapshot.rows("dictionaries").single().getString("id")
            val preview = File(root, "review.html")
            preview.writeText("<meta charset=utf-8><h1>ginkgo</h1><p>扇形叶片</p>")
            lateinit var reader: ReaderModel
            compose.runOnUiThread { reader = ReaderModel(context.applicationContext as Application, root) }
            compose.setContent { Reader(reader) }
            compose.waitUntil(30000) { !reader.busy }
            compose.runOnUiThread {
                reader.page = "Preview"
            }
            compose.onNodeWithText("词典实时预览").assertIsDisplayed()
            compose.onNodeWithText("词条").performTextInput("hello")
            compose.onNodeWithText("刷新").performClick()
            assertWebContent("document.body.innerText", "预览资源错误")
            assertWebContent("document.body.innerText", "A spoken greeting")
            captureReviewState("preview-diagnostics")
            compose.onNodeWithText("本地 HTML").performClick()
            compose.onNodeWithText("HTML file or folder").performTextInput(preview.path)
            compose.onNodeWithText("刷新预览").performClick()
            assertWebContent("document.body.innerText", "扇形叶片")
            captureReviewState("preview")
            compose.runOnUiThread { reader.page = "Settings" }
            compose.onNodeWithText("服务器连接").performClick()
            compose.onNodeWithText("Wikit 服务地址").assertIsDisplayed()
            captureReviewState("settings-connect")
            compose.onNodeWithText("取消").performClick()
            compose.onNodeWithText("服务器连接").assertIsDisplayed()
            compose.onNodeWithText("查词").performClick()
            compose.runOnUiThread { reader.search(id, "hello") }
            assertWebContent("document.body.innerText", "hello")
            assertTrue(reader.entry!!.getString("html").contains("data:audio/wav;base64,"))
            assertWebContent("""
                (() => {
                  const link = document.querySelector('a[data-wikit-audio]');
                  if (link && !document.querySelector('.wikit-pronunciation-error')) link.click();
                  return (document.querySelector('.wikit-pronunciation-error') || {}).innerText;
                })()
            """.trimIndent(), "发音无法播放")
            captureReviewState("audio-error")
        } finally { root.deleteRecursively() }
    }

    private fun tapWebLink(selector: String, scheme: String) {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val position = AtomicReference<FloatArray?>(null)
        compose.waitUntil(45000) {
            compose.runOnUiThread {
                val view = compose.activity.window.decorView.allViews.filterIsInstance<WebView>().firstOrNull()
                view?.evaluateJavascript("""
                    (() => {
                      const link = $selector;
                      if (!link || !link.href.startsWith('$scheme')) return null;
                      const r = link.getBoundingClientRect();
                      return [(r.x + r.width / 2) * devicePixelRatio, (r.y + r.height / 2) * devicePixelRatio];
                    })()
                """.trimIndent()) { json ->
                    if (json.startsWith("[")) {
                        val point = org.json.JSONArray(json)
                        val location = IntArray(2)
                        view.getLocationOnScreen(location)
                        position.set(floatArrayOf(location[0] + point.getDouble(0).toFloat(),
                            location[1] + point.getDouble(1).toFloat()))
                    }
                }
            }
            position.get() != null
        }
        val (x, y) = requireNotNull(position.get())
        val down = android.os.SystemClock.uptimeMillis()
        for (action in listOf(android.view.MotionEvent.ACTION_DOWN, android.view.MotionEvent.ACTION_UP)) {
            val touch = android.view.MotionEvent.obtain(down, android.os.SystemClock.uptimeMillis(), action, x, y, 0)
            try {
                touch.source = android.view.InputDevice.SOURCE_TOUCHSCREEN
                instrumentation.sendPointerSync(touch)
            } finally { touch.recycle() }
        }
    }

    private fun assertWebContent(script: String, value: String) {
        val text = AtomicReference("")
        compose.waitUntil(45000) {
            compose.runOnUiThread {
                compose.activity.window.decorView.allViews.filterIsInstance<WebView>().firstOrNull()
                    ?.evaluateJavascript(script) { text.set(it.orEmpty()) }
            }
            text.get().contains(value)
        }
    }

    private fun captureReviewState(name: String) {
        if (InstrumentationRegistry.getArguments().getString("wikitVisualReview") != "true") return
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        if (android.os.Build.VERSION.SDK_INT < 29) return
        val frameReady = AtomicReference(false)
        compose.runOnUiThread {
            val view = compose.activity.window.decorView.allViews.filterIsInstance<WebView>().firstOrNull()
            if (view == null) frameReady.set(true)
            else view.postVisualStateCallback(1, object : WebView.VisualStateCallback() {
                override fun onComplete(requestId: Long) { frameReady.set(true) }
            })
        }
        compose.waitUntil(10000) { frameReady.get() }
        instrumentation.waitForIdleSync()
        val resolver = instrumentation.targetContext.contentResolver
        val values = android.content.ContentValues().apply {
            put(android.provider.MediaStore.MediaColumns.DISPLAY_NAME, "$name.png")
            put(android.provider.MediaStore.MediaColumns.MIME_TYPE, "image/png")
            put(android.provider.MediaStore.MediaColumns.RELATIVE_PATH, "Download/WikitReview")
        }
        val bitmap = requireNotNull(instrumentation.uiAutomation.takeScreenshot())
        try {
            val content = requireNotNull(resolver.insert(android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI, values))
            requireNotNull(resolver.openOutputStream(content)).use { output ->
                check(bitmap.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, output))
            }
        } finally { bitmap.recycle() }
    }

    @Test fun readIndependentMdxFixture() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val root = java.nio.file.Files.createTempDirectory(instrumentation.targetContext.cacheDir.toPath(), "mdx-").toFile()
        try {
            val file = File(root, "unicode.mdx")
            instrumentation.context.assets.open(file.name).use { input -> file.outputStream().use(input::copyTo) }
            val snapshot = DictionaryService.call(root, "importFiles", "paths" to org.json.JSONArray().put(file.path))
            val id = snapshot.rows("dictionaries").single { it.getString("name") == "Unicode" }.getString("id")
            val entry = DictionaryService.call(root, "lookup", "dictionary" to id, "word" to "alias")
            assertTrue(entry.getString("html").contains("<b>文字</b>"))
        } finally { root.deleteRecursively() }
    }

    @Test fun importDictdDocumentsAndReadDefinition() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val root = java.nio.file.Files.createTempDirectory(context.cacheDir.toPath(), "formats-").toFile()
        val selected = mutableListOf<android.net.Uri>()
        val stem = "wikit-test-" + java.util.UUID.randomUUID()
        try {
            for ((suffix, data) in listOf("index" to "kat\tA\tD\nkatar\tD\tF\n", "dict" to "catQatar")) {
                val values = android.content.ContentValues().apply {
                    put(android.provider.MediaStore.MediaColumns.DISPLAY_NAME, "$stem.$suffix")
                    put(android.provider.MediaStore.MediaColumns.MIME_TYPE, "application/octet-stream")
                }
                val uri = requireNotNull(context.contentResolver.insert(android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI, values))
                selected.add(uri)
                requireNotNull(context.contentResolver.openOutputStream(uri)).use { it.write(data.toByteArray()) }
            }
            lateinit var reader: ReaderModel
            compose.runOnUiThread {
                reader = ReaderModel(context.applicationContext as Application, root)
            }
            compose.setContent { Reader(reader) }
            compose.waitUntil(30000) { !reader.busy }
            compose.onNodeWithText("添加词典").performClick()
            compose.onNodeWithText("从网址下载").performClick()
            compose.onNodeWithText("开始下载").assertIsNotEnabled()
            compose.onNodeWithText("取消").performClick()
            compose.onNodeWithText("连接在线词典").performClick()
            compose.onNodeWithText("连接服务器").assertIsNotEnabled()
            compose.onNodeWithText("取消").performClick()
            compose.onNodeWithText("导入本地文件").performClick()
            compose.onNodeWithText("开始导入").assertIsNotEnabled()
            compose.runOnUiThread { reader.prepareImport(selected) }
            compose.waitUntil(30000) { !reader.busy }
            compose.onNodeWithText("$stem.index").assertExists()
            compose.onNodeWithText("开始导入").performClick()
            compose.waitUntil(30000) { !reader.busy }
            val book = reader.snapshot.rows("dictionaries").single { it.getString("name") == stem }
            compose.onNodeWithText("$stem 已就绪").assertExists()
            compose.onNodeWithText("2 个").assertExists()
            compose.onNodeWithText("总大小").assertExists()
            assertEquals(1, reader.importStatistics?.getInt("companionFiles"))
            assertEquals(book.getString("id"), reader.importedBook?.getString("id"))
            compose.onNodeWithText("开始查词").performClick()
            compose.waitUntil(30000) { !reader.busy }
            compose.runOnUiThread { reader.search(book.getString("id"), "ka") }
            compose.waitUntil(30000) { !reader.busy }
            compose.onNodeWithText("katar").assertExists()
            compose.onNodeWithText("kat").performClick()
            compose.waitUntil(30000) { !reader.busy }
            assertTrue(reader.message, reader.entry?.getString("html")?.contains(">cat</article>") == true)
        } finally {
            selected.forEach { context.contentResolver.delete(it, null, null) }
            root.deleteRecursively()
        }
    }

    @Test fun switchDictionaryKeepsWord() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val root = java.nio.file.Files.createTempDirectory(instrumentation.targetContext.cacheDir.toPath(), "lookup").toFile()
        try {
            val books = listOf("First", "Second").map { name ->
                val file = File(root, "$name.wikit")
                instrumentation.context.assets.open(file.name).use { input -> file.outputStream().use(input::copyTo) }
                DictionaryService.call(root, "import", "source" to file.path).rows("dictionaries").single { it.getString("name") == name }.getString("id")
            }
            lateinit var reader: ReaderModel
            compose.runOnUiThread {
                reader = ReaderModel(instrumentation.targetContext.applicationContext as Application, root)
            }
            compose.setContent { Reader(reader) }
            compose.waitUntil(90000) { !reader.busy }
            compose.onNode(hasSetTextAction()).performTextInput("cat")
            compose.onNodeWithContentDescription("Look up").performClick()
            compose.waitUntil(90000) { (!reader.busy && reader.entry != null) || reader.message.isNotEmpty() }
            assertEquals(reader.message, 0, reader.entry?.optInt("count"))
            compose.onNodeWithText("没有找到词条").assertExists()
            compose.onNodeWithText("First").performClick()
            compose.onNodeWithText("Second").performClick()
            compose.waitUntil(90000) { (!reader.busy && reader.entry?.optString("dictionary") == books[1]) || reader.message.isNotEmpty() }
            assertEquals(reader.message, books[1], reader.entry?.optString("dictionary"))
            compose.onNodeWithText("cat").assertExists()
            assertTrue(reader.entry!!.getString("html").contains("cat is an animal"))
            val visibleText = AtomicReference("")
            compose.waitUntil(90000) {
                compose.runOnUiThread {
                    compose.activity.window.decorView.allViews.filterIsInstance<WebView>().firstOrNull()
                        ?.evaluateJavascript("document.body.innerText") { text -> visibleText.set(text) }
                }
                visibleText.get().contains("cat is an animal")
            }
            assertEquals(books[1], DictionaryService.call(root, "snapshot").getString("selected"))
            compose.onNodeWithContentDescription("写笔记").performClick()
            compose.onNode(hasSetTextAction() and hasText("笔记内容")).performTextInput("My entry note")
            compose.onNodeWithText("保存笔记").performClick()
            compose.waitUntil(10000) { !reader.busy && reader.page == "NoteDetail" }
            compose.onNodeWithText("My entry note").assertIsDisplayed()
            val note = DictionaryService.call(root, "snapshot").rows("wordNotes").single()
            assertEquals("My entry note", note.getString("text"))
            assertEquals(books[1], note.getJSONObject("entry").getString("dictionary"))
            compose.onNodeWithText("返回笔记").performClick()
            compose.onNodeWithText("My entry note").performClick()
            compose.onNodeWithText("打开词条").performClick()
            compose.waitUntil(10000) { !reader.busy && reader.page == "Search" }
            assertEquals(books[1], reader.entry?.optString("dictionary"))
            compose.onNodeWithText("历史").performClick()
            compose.onNodeWithText("清空历史").performClick()
            compose.onNodeWithText("当前设备").assertIsDisplayed()
            compose.onNodeWithText("记录数").assertIsDisplayed()
            captureReviewState("clear-history")
            compose.onNodeWithText("保留记录").performClick()
            compose.onNodeWithText("清空历史").assertIsDisplayed()
            assertTrue(DictionaryService.call(root, "snapshot").rows("history").isNotEmpty())
            compose.onNodeWithText("查词").performClick()
            compose.onNodeWithContentDescription("更多工具").performClick()
            compose.onNodeWithText("设置").performClick()
            compose.onNodeWithText("设置总览").assertIsDisplayed()
            compose.onNodeWithText("关于 Wikit").performClick()
            compose.onNodeWithText("MIT").assertIsDisplayed()
            compose.onNodeWithText("返回设置").performClick()
            compose.onNodeWithText("外观与主题").performClick()
            compose.onNodeWithText("预览夜间词条").performClick()
            compose.waitUntil(10000) { !reader.busy && reader.page == "Search" }
            assertEquals("dark", DictionaryService.call(root, "snapshot").getString("appearance"))
            assertWebContent("document.body.innerText", "cat is an animal")
            assertWebContent("getComputedStyle(document.documentElement).backgroundColor", "rgb(28, 33, 30)")
            captureReviewState("night")
        } finally { root.deleteRecursively() }
    }
}
