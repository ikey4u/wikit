package com.zhqli.wikit

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import android.text.format.Formatter
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import org.json.JSONObject

@Composable
internal fun LibraryDictionaries(model: ReaderModel, ready: Boolean) {
    val (local, online) = model.snapshot.rows("dictionaries").partition { it.isNull("server") }
    for ((label, books) in listOf("本地词典" to local, "在线词典" to online)) {
        if (books.isEmpty()) continue
        Text(label, style = MaterialTheme.typography.labelLarge)
        for (book in books) {
            val id = book.getString("id")
            OutlinedCard(onClick = { model.showDictionary(id) },
                enabled = ready, modifier = Modifier.fillMaxWidth().testTag("dictionary-details-$id")) {
                Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(book.getString("name"), fontWeight = FontWeight.SemiBold)
                    Text(if (book.isNull("server")) "本机文件" else book.getString("server"),
                        style = MaterialTheme.typography.bodySmall)
                }
            }
        }
    }
}

@Composable
internal fun DictionaryDetailsPage(model: ReaderModel, ready: Boolean) {
    val details = model.dictionaryDetails ?: return
    val id = details.getString("id")
    val online = !details.isNull("server")
    var confirming by remember(id) { mutableStateOf(false) }
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(details.getString("name"), Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
            Button({ model.choose(id) }, enabled = ready) { Text("查词") }
        }
        DetailRow("来源", if (online) "在线服务器" else "本机文件")
        if (online) DetailRow("服务器", details.getString("server"))
        if (!details.isNull("filename")) DetailRow("词典文件", details.getString("filename"))
        DetailRow("语言", if (details.isNull("language")) "未标注" else details.getString("language"))
        if (!details.isNull("format")) DetailRow("格式", details.getString("format"))
        val companions = details.getJSONArray("companions")
        if (companions.length() > 0) {
            DetailRow("配套文件", List(companions.length(), companions::getString).joinToString("、"))
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            OutlinedButton({ model.page = "Library" }) { Text("返回词库") }
            TextButton({ confirming = true }, enabled = ready) {
                Text(if (online) "移除服务器" else "移除词典", color = MaterialTheme.colorScheme.error)
            }
        }
    }
    if (confirming) AlertDialog(onDismissRequest = { confirming = false },
        title = { Text(if (online) "移除这个服务器？" else "移除这部词典？") },
        text = { Text(if (online) "此服务器上的 ${details.getInt("sourceCount")} 部词典将从词库中移除。" else "词典会从词库中移除。") },
        confirmButton = { TextButton({ confirming = false; model.removeDictionarySource(id) }) { Text("确认移除") } },
        dismissButton = { TextButton({ confirming = false }) { Text("取消") } })
}

@Composable
private fun DetailRow(label: String, value: String) {
    HorizontalDivider()
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(label, fontWeight = FontWeight.Medium)
        Text(value, Modifier.weight(1f), textAlign = TextAlign.End,
            color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
internal fun ColumnScope.LookupCandidates(candidates: List<JSONObject>, ready: Boolean, choose: (String) -> Unit) {
    Text("查询结果", style = MaterialTheme.typography.headlineMedium)
    Text("当前词典", style = MaterialTheme.typography.labelLarge)
    Column(Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState())) {
        for (candidate in candidates) {
            val word = candidate.getString("word")
            TextButton({ choose(word) }, enabled = ready,
                modifier = Modifier.fillMaxWidth().testTag("lookup-candidate-$word")) {
                Column(Modifier.fillMaxWidth()) {
                    Text(word, fontWeight = FontWeight.SemiBold)
                    val excerpt = candidate.getString("excerpt")
                    if (excerpt.isNotEmpty()) Text(excerpt, style = MaterialTheme.typography.bodySmall,
                        maxLines = 2, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            HorizontalDivider()
        }
    }
}


@Composable
internal fun ImportFlow(model: ReaderModel, ready: Boolean) {
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Text("选择来源  /  检查与索引  /  完成", style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant)
        when (model.page) {
            "ImportProgress" -> {
                val progress = model.importProgress
                val phase = progress?.optString("phase") ?: "checkingFiles"
                val title = when (phase) {
                    "readingIndex" -> "正在读取词典索引"
                    "checkingIndex" -> "正在校验词典索引"
                    "registering" -> "正在注册词典"
                    else -> "正在检查文件"
                }
                Text(title, style = MaterialTheme.typography.titleLarge)
                val total = progress?.optInt("totalWords") ?: 0
                if (progress != null && total > 0) {
                    val count = progress.getInt("checkedWords")
                    LinearProgressIndicator(progress = { count.toFloat() / total }, modifier = Modifier.fillMaxWidth())
                    Text("已校验 $count / $total 个词头")
                } else {
                    LinearProgressIndicator(Modifier.fillMaxWidth())
                }
                ImportRow("文件检查", if (phase == "checkingFiles") "进行中" else "完成")
                ImportRow("读取与校验索引", when (phase) {
                    "checkingFiles" -> "等待"
                    "registering" -> "完成"
                    else -> "进行中"
                })
                ImportRow("注册词典", if (phase == "registering") "进行中" else "等待")
            }
            "ImportSuccess" -> {
                val book = model.importedBook
                Text(book?.let { "${it.getString("name")} 已就绪" } ?: "词典已就绪",
                    style = MaterialTheme.typography.titleLarge)
                Text("已加入本地词库。")
                model.importStatistics?.let { stats ->
                    val context = LocalContext.current
                    val css = Formatter.formatFileSize(context, stats.getLong("embeddedCssBytes"))
                    val js = Formatter.formatFileSize(context, stats.getLong("embeddedJsBytes"))
                    ImportRow("词头", "${stats.getInt("indexedWords")} 个")
                    ImportRow("资源", "${stats.getInt("companionFiles")} 个配套文件 · ${stats.getInt("audioArchives")} 个 MDD · ${stats.getInt("archivedAudio")} 条归档音频 · ${stats.getInt("looseAudio")} 个外挂音频")
                    ImportRow("内嵌资源", "CSS $css · JS $js")
                    ImportRow("总大小", Formatter.formatFileSize(context, stats.getLong("bytes")))
                }
                if (book != null) {
                    val id = book.getString("id")
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Button({ model.choose(id) }, enabled = ready) { Text("开始查词") }
                        OutlinedButton({ model.showDictionary(id) }, enabled = ready) { Text("查看词典") }
                    }
                }
            }
            "ImportError" -> {
                Text("无法导入词典", style = MaterialTheme.typography.titleLarge)
                Text(model.message, color = MaterialTheme.colorScheme.error)
                Button(model::retryImport, enabled = ready) { Text("重新导入") }
            }
        }
        TextButton({ model.page = "Library" }) { Text("返回词库") }
    }
}

@Composable
private fun ImportRow(label: String, value: String) {
    HorizontalDivider()
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(label, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(value, Modifier.weight(1f), textAlign = TextAlign.End)
    }
}

@Composable
internal fun DictionarySourcePage(model: ReaderModel, ready: Boolean) {
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { files ->
        if (files.isNotEmpty()) model.prepareImport(files)
    }
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        when (model.page) {
            "AddSource" -> {
                for ((page, title, description) in listOf(
                    Triple("ImportFile", "导入本地文件", "选择词典主文件、MDD 和外挂音频"),
                    Triple("Download", "从网址下载", "保存到设备，可离线使用"),
                    Triple("Connect", "连接在线词典", "使用 Wikit 服务器查词")
                )) {
                    OutlinedCard(onClick = { model.openSource(page) }, enabled = ready,
                        modifier = Modifier.fillMaxWidth()) {
                        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text(title, fontWeight = FontWeight.SemiBold)
                            Text(description, style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
            "ImportFile" -> {
                OutlinedButton({ picker.launch(arrayOf("*/*")) }, enabled = ready) { Text("选择词典文件") }
                Text("Wikit、MDX、StarDict、DICT、XDXF，可同时选择配套文件。",
                    style = MaterialTheme.typography.bodySmall)
                model.importNames.forEach { Text(it) }
                Button(model::importPrepared, enabled = ready && model.importNames.isNotEmpty()) { Text("开始导入") }
            }
            "Download", "Connect" -> {
                val online = model.page == "Connect"
                OutlinedTextField(model.importAddress, { model.importAddress = it }, Modifier.fillMaxWidth(),
                    enabled = ready, singleLine = true,
                    label = { Text(if (online) "Wikit 服务地址" else "词典文件地址") })
                Text(if (online) "查词时从服务器读取释义与发音。" else "配套文件应与词典放在同一服务器目录。",
                    style = MaterialTheme.typography.bodySmall)
                Button({
                    val address = model.importAddress.trim()
                    if (online) model.connect(address) else model.importFrom(address)
                }, enabled = ready && model.importAddress.isNotBlank()) {
                    Text(if (online) "连接服务器" else "开始下载")
                }
            }
        }
        val selecting = model.page == "AddSource"
        TextButton({ if (selecting) model.page = "Library" else model.cancelSource() }) {
            Text(if (selecting) "返回词库" else "取消")
        }
    }
}
