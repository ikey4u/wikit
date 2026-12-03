package com.zhqli.wikit

import android.os.Build
import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.focusable
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.automirrored.filled.ArrowForward
import androidx.compose.material.icons.filled.ArrowDropDown
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.Alignment
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.viewmodel.compose.viewModel
import dev.zebkit.ZebkitViewer
import org.json.JSONObject
import kotlinx.coroutines.delay

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        ZebkitViewer.initIcu(this, "zebkit/icudtl.dat")
        setContent { Reader(viewModel()) }
    }
}

@Composable
private fun EntryView(entry: JSONObject, modifier: Modifier, dictionaryEntry: Boolean = false) {
    val html = entry.getString("html")
    val base = entry.getString("baseUrl")
    val darkPaper = MaterialTheme.colorScheme.background == darkReaderColors.background
    val document = remember(html, dictionaryEntry, darkPaper) {
        if (dictionaryEntry) {
            val media = if (darkPaper) "all" else "not all"
            html.replaceFirst(
                "id=\"wikit-night\" media=\"(prefers-color-scheme: dark)\"",
                "id=\"wikit-night\" media=\"$media\"",
            )
        } else html
    }
    key(document, base) {
        AndroidView(modifier = modifier, factory = { context ->
            WebView(context).apply {
                // API 29's emulated GLES compositor can erase siblings when drawing a WebView.
                if (Build.VERSION.SDK_INT == 29 && Build.HARDWARE in setOf("ranchu", "goldfish")) {
                    setLayerType(View.LAYER_TYPE_SOFTWARE, null)
                }
                tag = ZebkitViewer(this)
                loadDataWithBaseURL(base, document, "text/html", "UTF-8", null)
            }
        }, onRelease = { (it.tag as ZebkitViewer).destroy(); it.destroy() }, update = {})
    }
}

@Composable
private fun Choice(label: String, items: List<Pair<String, String>>, enabled: Boolean = true, choose: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        OutlinedButton(onClick = { open = true }, enabled = enabled && items.isNotEmpty()) { Text(label) }
        DropdownMenu(open, onDismissRequest = { open = false }) {
            items.forEach { (id, name) -> DropdownMenuItem(text = { Text(name) }, onClick = { open = false; choose(id) }) }
        }
    }
}

private val lightReaderColors = lightColorScheme(
    primary = Color(0xff345741), onPrimary = Color.White,
    secondaryContainer = Color(0xffdee5d6), onSecondaryContainer = Color(0xff345741),
    background = Color(0xfffbfaf6), surface = Color(0xfffffefb), surfaceContainer = Color(0xfff1f2e9),
    onSurface = Color(0xff252b27), onSurfaceVariant = Color(0xff626b62), outlineVariant = Color(0xffd8dacf),
)
private val darkReaderColors = darkColorScheme(
    primary = Color(0xffafc9a7), onPrimary = Color(0xff143625),
    secondaryContainer = Color(0xff334234), onSecondaryContainer = Color(0xffc9e4d2),
    background = Color(0xff1c211e), surface = Color(0xff1c211e), surfaceContainer = Color(0xff2a322a),
    onSurface = Color(0xffe8eadf), onSurfaceVariant = Color(0xffb1b9ad), outlineVariant = Color(0xff414b41),
)

private val pageTitle = mapOf("Search" to "查词", "Favorites" to "收藏", "History" to "历史",
    "AddSource" to "添加词典", "ImportFile" to "导入本地词典", "Download" to "下载到本机", "Connect" to "连接在线词典",
    "ImportProgress" to "导入与索引进度", "ImportSuccess" to "导入完成", "ImportError" to "导入失败",
    "Library" to "词库", "DictionaryDetails" to "词典详情", "Preview" to "词典实时预览", "Notes" to "笔记",
    "ClearHistory" to "清空历史确认",
    "NoteDetail" to "词条笔记", "NoteEditor" to "编辑笔记", "LegacyNotes" to "旧版笔记",
    "ReadingPreferences" to "阅读偏好", "Settings" to "设置总览", "Appearance" to "外观", "About" to "关于与版本")

@Composable
private fun LookupField(query: String, update: (String) -> Unit, clear: () -> Unit,
                        enabled: Boolean, submit: () -> Unit) {
    val palette = MaterialTheme.colorScheme
    val dark = palette.background == darkReaderColors.background
    val focus = remember { FocusRequester() }
    var focused by remember { mutableStateOf(false) }
    val shell = RoundedCornerShape(8.dp)
    val edge = if (focused) palette.primary else if (dark) Color(0xff758274) else Color(0xffa8b3a7)
    Row(Modifier.fillMaxWidth().height(54.dp).background(palette.surface, shell)
        .border(if (focused) 2.dp else 1.dp, edge, shell)
        .padding(start = 13.dp, end = 3.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(Icons.Default.Search, null, Modifier.size(18.dp), tint = palette.onSurfaceVariant)
        Spacer(Modifier.width(10.dp))
        BasicTextField(query, update, modifier = Modifier.weight(1f).focusRequester(focus)
            .onFocusChanged { focused = it.isFocused }.semantics { contentDescription = "查词输入框" },
            textStyle = MaterialTheme.typography.bodyLarge.copy(color = palette.onSurface),
            cursorBrush = SolidColor(palette.primary), singleLine = true,
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { if (enabled) submit() }),
            decorationBox = { field -> Box {
                if (query.isEmpty()) Text("输入单词或词组", color = palette.onSurfaceVariant)
                field()
            } })
        Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
            if (query.isNotEmpty()) IconButton({ clear(); focus.requestFocus() }, Modifier.fillMaxSize()) {
                Text("×", fontSize = 22.sp, modifier = Modifier.semantics { contentDescription = "清除输入" })
            }
        }
        Button(onClick = submit, enabled = enabled, modifier = Modifier.width(62.dp).height(48.dp)
            .semantics { contentDescription = "Look up" }, shape = RoundedCornerShape(5.dp),
            contentPadding = PaddingValues(0.dp),
            colors = ButtonDefaults.buttonColors(containerColor = if (dark) Color(0xffbdd6b6) else Color(0xff31563e),
                contentColor = if (dark) Color(0xff17251d) else Color.White,
                disabledContainerColor = palette.surfaceContainer, disabledContentColor = palette.onSurfaceVariant)) {
            Text("查词", fontWeight = FontWeight.SemiBold)
        }
    }
}

private data class BookOption(val id: String, val name: String, val server: String?)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DictionaryMenu(books: List<BookOption>, selected: String, enabled: Boolean,
                           choose: (String) -> Unit, add: () -> Unit) {
    var expanded by remember { mutableStateOf(false) }
    val current = books.firstOrNull { it.id == selected }
    val palette = MaterialTheme.colorScheme
    TextButton(onClick = { expanded = true }, enabled = enabled,
        contentPadding = PaddingValues(horizontal = 1.dp)) {
        Icon(painterResource(R.drawable.ic_book), null, Modifier.size(16.dp))
        Spacer(Modifier.width(8.dp))
        Row(Modifier.weight(1f, fill = false), verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("选择词典", style = MaterialTheme.typography.labelMedium, color = palette.onSurfaceVariant)
            current?.let {
                Text(it.name, Modifier.weight(1f, fill = false), style = MaterialTheme.typography.labelMedium,
                    maxLines = 1, overflow = TextOverflow.Ellipsis)
                VerticalDivider(Modifier.height(16.dp), color = palette.outlineVariant)
                Text(if (it.server == null) "本地" else "在线", style = MaterialTheme.typography.labelSmall)
            }
        }
        Icon(Icons.Default.ArrowDropDown, null, Modifier.size(18.dp))
    }
    if (expanded) {
        ModalBottomSheet(onDismissRequest = { expanded = false }, containerColor = palette.surface,
            shape = RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp)) {
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(start = 22.dp, end = 22.dp, bottom = 28.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("选择词典", Modifier.weight(1f), fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
                    IconButton({ expanded = false }) {
                        Text("×", fontSize = 24.sp, modifier = Modifier.semantics { contentDescription = "关闭" })
                    }
                }
                for (online in listOf(false, true)) {
                    val group = books.filter { (it.server != null) == online }
                    if (group.isEmpty()) continue
                    Text(if (online) "在线词典" else "本地词典", Modifier.padding(top = 16.dp, bottom = 4.dp),
                        style = MaterialTheme.typography.labelMedium, color = palette.primary)
                    group.forEach { book ->
                        DropdownMenuItem(
                            contentPadding = PaddingValues(horizontal = 4.dp, vertical = 5.dp),
                            leadingIcon = { Icon(painterResource(if (online) R.drawable.ic_globe else R.drawable.ic_drive), null,
                                Modifier.size(18.dp), tint = palette.primary) },
                            text = {
                                Column {
                                    Text(book.name, fontWeight = FontWeight.Medium)
                                    Text(book.server ?: "本机文件", style = MaterialTheme.typography.bodySmall,
                                        color = palette.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                }
                            },
                            trailingIcon = {
                                if (selected == book.id) Icon(Icons.Default.Check, "已选中", tint = palette.primary)
                                else Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, null)
                            },
                            onClick = { expanded = false; if (selected != book.id) choose(book.id) })
                        HorizontalDivider(color = palette.outlineVariant)
                    }
                }
                TextButton({ expanded = false; add() }, contentPadding = PaddingValues(horizontal = 0.dp)) {
                    Text("＋  添加词典", fontWeight = FontWeight.SemiBold)
                }
            }
        }
    }
}

@Composable
internal fun Reader(model: ReaderModel) {
    val dark = when (model.snapshot.optString("appearance")) {
        "dark" -> true
        "light" -> false
        else -> isSystemInDarkTheme()
    }
    val books = model.snapshot.rows("dictionaries").map {
        BookOption(it.getString("id"), it.getString("name"), if (it.isNull("server")) null else it.getString("server"))
    }
    val ready = !model.busy
    BackHandler(model.page != "Search" || model.entry != null) {
        when (model.page) {
            "NoteEditor" -> model.cancelNote()
            "NoteDetail", "LegacyNotes" -> model.page = "Notes"
            "ClearHistory" -> model.page = "History"
            "ImportFile", "Download", "Connect" -> model.cancelSource()
            "Notes", "Preview", "Settings", "DictionaryDetails", "AddSource", "ImportProgress", "ImportSuccess", "ImportError" -> model.page = "Library"
            "Appearance", "About" -> model.page = "Settings"
            "ReadingPreferences" -> model.closeReadingPreferences()
            "Search" -> model.clear()
            else -> model.page = "Search"
        }
    }
    MaterialTheme(colorScheme = if (dark) darkReaderColors else lightReaderColors) {
        val view = LocalView.current
        val surface = MaterialTheme.colorScheme.surface
        SideEffect {
            val window = (view.context as? android.app.Activity)?.window
            if (window != null) {
                window.statusBarColor = surface.toArgb()
                window.navigationBarColor = surface.toArgb()
                WindowCompat.getInsetsController(window, view).apply {
                    isAppearanceLightStatusBars = !dark
                    isAppearanceLightNavigationBars = !dark
                }
            }
        }
        Surface(modifier = Modifier.fillMaxSize()) {
            BoxWithConstraints(Modifier.safeDrawingPadding()) {
                val wide = maxWidth >= 800.dp
                val mainPages = listOf("Search", "Favorites", "History", "Library")
                val icons = listOf(R.drawable.ic_lookup, R.drawable.ic_star, R.drawable.ic_clock, R.drawable.ic_book)
                val destination = when {
                    model.page == "ClearHistory" -> "History"
                    model.page in mainPages -> model.page
                    else -> "Library"
                }
                Column {
                    Row(Modifier.weight(1f)) {
                        if (wide) NavigationRail {
                            mainPages.forEachIndexed { index, page ->
                                NavigationRailItem(destination == page, { model.page = page },
                                    icon = { Icon(painterResource(icons[index]), null, Modifier.size(22.dp)) }, label = { Text(pageTitle.getValue(page)) })
                            }
                        }
                        Column(Modifier.fillMaxSize().padding(horizontal = 20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            if (model.page != "Search") Text(pageTitle.getValue(model.page), style = MaterialTheme.typography.headlineMedium)
                            else ReaderHeader { if (it == "ReadingPreferences") model.editReadingPreferences() else model.page = it }
                            ReaderPage(model, ready, books)
                        }
                    }
                    if (!wide) HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                    if (!wide) NavigationBar(containerColor = MaterialTheme.colorScheme.surface, tonalElevation = 0.dp) {
                        mainPages.forEachIndexed { index, page ->
                            NavigationBarItem(destination == page, { model.page = page },
                                icon = { Icon(painterResource(icons[index]), null, Modifier.size(22.dp)) }, label = { Text(pageTitle.getValue(page)) })
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ReaderHeader(navigate: (String) -> Unit) {
    var showingTools by remember { mutableStateOf(false) }
    val accent = MaterialTheme.colorScheme.primary
    Row(Modifier.fillMaxWidth().height(57.dp), verticalAlignment = Alignment.CenterVertically) {
        Canvas(Modifier.size(23.dp, 24.dp)) {
            val unit = size.width / 23
            withTransform({ rotate(9f) }) {
                listOf(19, 15, 22).forEachIndexed { index, height ->
                    drawRect(accent,
                        topLeft = Offset((3 + index * 7) * unit, size.height - height * unit),
                        size = Size(4 * unit, height * unit))
                }
            }
        }
        Spacer(Modifier.width(8.dp))
        Text("Wikit", fontFamily = FontFamily.Serif, fontStyle = FontStyle.Italic,
            fontWeight = FontWeight.Bold, fontSize = 29.sp)
        Spacer(Modifier.weight(1f))
        Box {
            IconButton({ showingTools = true }) {
                Text("⋯", fontSize = 24.sp, modifier = Modifier.semantics { contentDescription = "更多工具" })
            }
            DropdownMenu(expanded = showingTools, onDismissRequest = { showingTools = false }) {
                listOf("Notes", "Preview", "ReadingPreferences", "Library", "Settings").forEach { destination ->
                    DropdownMenuItem(text = { Text(if (destination == "Settings") "设置" else pageTitle.getValue(destination)) }, onClick = {
                        showingTools = false
                        navigate(destination)
                    })
                }
            }
        }
    }
}

@Composable
private fun ColumnScope.ReaderPage(model: ReaderModel, ready: Boolean, books: List<BookOption>) {
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    val view = LocalView.current
    val recoveryFocus = remember { FocusRequester() }
    val dismissKeyboard = {
        keyboard?.hide()
        focus.clearFocus(force = true)
        (view.context as? android.app.Activity)?.window?.let { window ->
            WindowCompat.getInsetsController(window, view).hide(WindowInsetsCompat.Type.ime())
        }
    }
    LaunchedEffect(model.entry, model.failedLookupServer, model.page) {
        if (model.entry != null || model.failedLookupServer != null) {
            dismissKeyboard()
            if (model.page == "Search" && model.failedLookupServer != null) recoveryFocus.requestFocus()
        }
    }
    val submit = {
        if (ready && model.query.isNotBlank() && books.isNotEmpty()) {
            dismissKeyboard()
            model.search()
        }
    }
    if (model.busy && model.page != "ImportProgress") LinearProgressIndicator(Modifier.fillMaxWidth())
    if (model.message.isNotEmpty() && model.page != "ImportError") Text(model.message, color = MaterialTheme.colorScheme.primary)
    when (model.page) {
        "Search" -> {
            val colors = MaterialTheme.colorScheme
            if (books.isEmpty()) {
                if (ready) Column(Modifier.fillMaxWidth().padding(top = 48.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text("添加第一部词典", style = MaterialTheme.typography.headlineMedium)
                    Text("可以导入设备上的词典，也可以连接提供查词服务的服务器。", color = colors.onSurfaceVariant)
                    FilledTonalButton({ model.page = "AddSource" }) { Text("添加词典") }
                }
            } else {
                val canSearch = ready && model.query.isNotBlank()
                LookupField(model.query, {model.query = it}, {model.clear()}, canSearch, submit)
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.weight(1f)) { DictionaryMenu(books, model.selected, ready, model::choose) { model.page = "AddSource" } }
                    if (model.entry != null && (model.position > 0 || model.canAdvance)) {
                        IconButton({ model.browse(model.position - 1) }, enabled = ready && model.position > 0) {
                            Icon(Icons.AutoMirrored.Filled.KeyboardArrowLeft, "Previous word")
                        }
                        IconButton({ model.browse(model.position + 1) }, enabled = ready && model.canAdvance) {
                            Icon(Icons.AutoMirrored.Filled.KeyboardArrowRight, "Next word")
                        }
                    }
                    model.entry?.takeIf { it.getInt("count") > 0 && it.rows("candidates").isEmpty() }?.let { entry ->
                        val word = entry.getString("word")
                        val book = entry.getString("dictionary")
                        IconButton({ model.editNote(linkCurrent = true) }, enabled = ready) {
                            Icon(painterResource(R.drawable.ic_note), "写笔记")
                        }
                        val saved = model.snapshot.rows("favorites").any { it.optString("word") == word && it.optString("dictionary") == book }
                        IconButton({ model.mutate("favorite", "dictionary" to book, "word" to word) }, enabled = ready) {
                            if (saved) Icon(Icons.Default.Star, "Unfavorite", tint = colors.primary)
                            else Icon(painterResource(R.drawable.ic_star), "Favorite")
                        }
                    }
                }
                HorizontalDivider(color = colors.outlineVariant)
            }
            model.failedLookupServer?.let { server ->
                val local = books.firstOrNull { it.server == null }
                Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(top = 18.dp)
                    .focusRequester(recoveryFocus).focusable(),
                    verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text("在线词典连接失败", style = MaterialTheme.typography.headlineSmall)
                    Text("无法访问 $server。查询词已保留。", color = colors.onSurfaceVariant)
                    Button({ model.search() }, enabled = ready && model.query.isNotBlank()) { Text("重试") }
                    if (local != null) {
                        OutlinedButton({ model.choose(local.id) }, enabled = ready) { Text("换用本地词典") }
                    }
                    TextButton({ model.openSource("Connect", returnPage = "Search") }, enabled = ready) { Text("连接设置") }
                }
            }
            model.entry?.let { entry ->
                val candidates = entry.rows("candidates")
                if (candidates.isNotEmpty()) {
                    LookupCandidates(candidates, ready) { model.search(entry.getString("dictionary"), it, exact = true) }
                } else if (entry.getInt("count") == 0) Text("没有找到词条")
                else EntryView(entry, Modifier.fillMaxWidth().weight(1f), dictionaryEntry = true)
            }
        }
        "Library" -> Library(model, ready)
        "AddSource", "ImportFile", "Download", "Connect" -> DictionarySourcePage(model, ready)
        "DictionaryDetails" -> DictionaryDetailsPage(model, ready)
        "ImportProgress", "ImportSuccess", "ImportError" -> ImportFlow(model, ready)
        "Notes", "NoteDetail", "NoteEditor", "LegacyNotes", "ReadingPreferences" -> FolioReadingPages(model)
        "Settings", "Appearance", "About" -> FolioSettingsPages(model)
        "Preview" -> {
            var fileMode by rememberSaveable { mutableStateOf(false) }
            var path by rememberSaveable { mutableStateOf("") }
            var word by rememberSaveable { mutableStateOf(model.query) }
            var live by rememberSaveable { mutableStateOf(false) }
            val focus = LocalFocusManager.current
            val canPreview = ready && model.selected.isNotBlank() && word.isNotBlank()
            Row {
                if (!fileMode) TextButton({ focus.clearFocus(); model.previewWord(word, true) }, enabled = canPreview) {
                    Text("资源诊断")
                }
                TextButton({ fileMode = !fileMode; live = false; model.clearPreview() }, enabled = ready) {
                    Text(if (fileMode) "预览词条" else "本地 HTML")
                }
            }
            if (fileMode) {
                fun refresh() {
                    if (!ready || path.isBlank()) return
                    focus.clearFocus()
                    model.openPreview(path)
                }
                OutlinedTextField(path, { path = it }, label = { Text("HTML file or folder") },
                    singleLine = true, keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { refresh() }))
                Row {
                    Button(::refresh, enabled = ready && path.isNotBlank()) { Text("刷新预览") }
                    TextButton({ live = !live }, enabled = path.isNotBlank()) { Text(if (live) "停止实时预览" else "实时预览") }
                }
            } else {
                val name = books.firstOrNull { it.id == model.selected }?.name ?: "先在词库添加一部词典"
                Text(name, style = MaterialTheme.typography.labelMedium)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(word, { word = it }, modifier = Modifier.weight(1f), label = { Text("词条") },
                        singleLine = true, keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                        keyboardActions = KeyboardActions(onDone = { if (canPreview) { focus.clearFocus(); model.previewWord(word, false) } }))
                    Button({ focus.clearFocus(); model.previewWord(word, false) }, enabled = canPreview) { Text("刷新") }
                }
            }
            LaunchedEffect(fileMode, live, path) {
                while (fileMode && live && path.isNotBlank()) { delay(1500); if (!model.busy) model.openPreview(path) }
            }
            model.preview?.let { EntryView(it, Modifier.fillMaxWidth().weight(1f), dictionaryEntry = !fileMode) }
        }
        "ClearHistory" -> {
            val count = model.snapshot.rows("history").size
            OutlinedCard(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Text("清空这台设备的浏览记录？", style = MaterialTheme.typography.titleMedium)
                    Text("将移除全部浏览历史。已收藏的词条和笔记不会受影响。")
                    listOf("范围" to "当前设备", "记录数" to "$count 条", "可恢复性" to "清空后不可恢复").forEach { (title, value) ->
                        HorizontalDivider()
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                            Text(title)
                            Text(value)
                        }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton({ model.page = "History" }, enabled = ready) { Text("保留记录") }
                        Button(model::clearHistory, enabled = ready && count > 0) { Text("确认清空") }
                    }
                }
            }
        }
        else -> {
            val rows = model.snapshot.rows(model.page.lowercase())
            if (model.page == "History" && rows.isNotEmpty()) {
                TextButton({ model.page = "ClearHistory" }, enabled = ready) { Text("清空历史") }
            }
            if (rows.isEmpty()) Text("No " + model.page.lowercase() + " yet")
            Column(Modifier.verticalScroll(rememberScrollState())) {
                rows.forEach { row -> TextButton({ model.search(row.getString("dictionary"), row.getString("word")) }, enabled = ready) { Text(row.getString("word")) } }
            }
        }
    }
}

@Composable
private fun Library(model: ReaderModel, ready: Boolean) {
    var removal by remember { mutableStateOf<Int?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Button({ model.page = "AddSource" }, enabled = ready) { Text("添加词典") }
        LibraryDictionaries(model, ready)
        val sources = model.snapshot.optJSONArray("sources")
        repeat(sources?.length() ?: 0) { index ->
            Text(sources!!.getString(index))
            TextButton({ removal = index }, enabled = ready) { Text("移除来源") }
        }
        removal?.let { index -> AlertDialog(onDismissRequest = { removal = null }, title = { Text("Remove this source?") },
            confirmButton = { TextButton({ removal = null; model.mutate("removeSource", "index" to index) }) { Text("Remove") } },
            dismissButton = { TextButton({ removal = null }) { Text("取消") } }) }
        TextButton({ model.page = "Notes" }) { Text("笔记") }
        TextButton({ model.page = "Preview" }) { Text("预览") }
        TextButton(model::editReadingPreferences) { Text("阅读偏好") }
        TextButton({ model.page = "Settings" }) { Text("设置") }
        Choice("外观", listOf("system", "light", "dark").map { it to it }, ready) { model.mutate("appearance", "appearance" to it) }
    }
}
