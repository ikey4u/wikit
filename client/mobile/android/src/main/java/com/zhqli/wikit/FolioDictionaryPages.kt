package com.zhqli.wikit

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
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
                Text("正在检查文件并建立索引", style = MaterialTheme.typography.titleLarge)
                LinearProgressIndicator(Modifier.fillMaxWidth())
            }
            "ImportSuccess" -> {
                val book = model.importedBook
                Text(book?.let { "${it.getString("name")} 已就绪" } ?: "词典已就绪",
                    style = MaterialTheme.typography.titleLarge)
                Text("已加入本地词库。")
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
                Button({ model.page = "Library" }, enabled = ready) { Text("重新导入") }
            }
        }
        TextButton({ model.page = "Library" }) { Text("返回词库") }
    }
}
