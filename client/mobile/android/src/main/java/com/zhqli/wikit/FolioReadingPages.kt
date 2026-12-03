package com.zhqli.wikit

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject

@Composable
internal fun ColumnScope.FolioReadingPages(model: ReaderModel) {
    val ready = !model.busy
    when (model.page) {
        "Notes" -> Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            val notes = model.snapshot.rows("wordNotes")
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                Button({ model.editNote() }, enabled = ready) { Text("＋ 新建") }
            }
            if (notes.isEmpty() && model.notes.isEmpty()) Text("暂无笔记")
            for (note in notes) {
                TextButton({ model.showNote(note.getInt("id")) }, modifier = Modifier.fillMaxWidth()) {
                    Column(Modifier.fillMaxWidth()) {
                        Text(note.getString("title"), fontWeight = FontWeight.SemiBold)
                        Text(note.getString("text"), maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                }
                HorizontalDivider()
            }
            if (model.snapshot.optString("notes").isNotEmpty()) {
                TextButton({ model.page = "LegacyNotes" }) { Text("旧版笔记") }
            }
        }
        "NoteDetail" -> model.wordNote?.let { note ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                TextButton({ model.editNote(note) }, enabled = ready) { Text("编辑") }
            }
            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(note.getString("title"), style = MaterialTheme.typography.titleLarge)
                Text(note.getString("text"))
                note.optJSONObject("entry")?.let { entry ->
                    val dictionary = entry.getString("dictionary")
                    val available = model.snapshot.rows("dictionaries").any { it.getString("id") == dictionary }
                    OutlinedButton(
                        { model.search(dictionary, entry.getString("word")) },
                        enabled = ready && available,
                    ) { Text("打开词条") }
                    if (!available) Text("词典来源暂不可用")
                }
            }
            TextButton({ model.page = "Notes" }) { Text("返回笔记") }
        }
        "NoteEditor" -> {
            OutlinedTextField(model.noteTitle, { model.noteTitle = it }, Modifier.fillMaxWidth(),
                label = { Text("标题") }, singleLine = true)
            OutlinedTextField(model.noteText, { model.noteText = it }, Modifier.fillMaxWidth().weight(1f),
                label = { Text("笔记内容") })
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                TextButton(model::cancelNote) { Text("取消") }
                Button(model::saveWordNote, enabled = ready && model.noteTitle.isNotBlank() && model.noteText.isNotBlank()) {
                    Text("保存笔记")
                }
            }
        }
        "LegacyNotes" -> {
            OutlinedTextField(model.notes, { model.notes = it }, Modifier.fillMaxWidth().weight(1f),
                label = { Text("旧版笔记内容") })
            Button({ model.mutate("saveNotes", "notes" to model.notes) }, enabled = ready) { Text("保存笔记") }
        }
        "ReadingPreferences" -> ReadingPreferencesPage(model)
    }
}

@Composable
private fun ReadingPreferencesPage(model: ReaderModel) {
    val saved = model.snapshot.optJSONObject("reading")
    var fontSize by rememberSaveable { mutableIntStateOf(saved?.optInt("fontSize", 17) ?: 17) }
    var lineSpacing by rememberSaveable { mutableIntStateOf(saved?.optInt("lineSpacing", 18) ?: 18) }
    var preserveStyle by rememberSaveable { mutableStateOf(saved?.optBoolean("preserveDictionaryStyle", true) ?: true) }
    var bilingual by rememberSaveable { mutableStateOf(saved?.optBoolean("bilingualExamples", true) ?: true) }
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        PreferenceOptions("正文字号", listOf(17 to "标准 · 17px", 19 to "较大 · 19px", 22 to "最大 · 22px"), fontSize) {
            fontSize = it
        }
        PreferenceOptions("行间距", listOf(18 to "舒适 · 1.8", 15 to "紧凑 · 1.5", 20 to "宽松 · 2.0"), lineSpacing) {
            lineSpacing = it
        }
        PreferenceToggle("保留词典原始样式", "优先加载词典自带样式和资源。", preserveStyle) { preserveStyle = it }
        PreferenceToggle("显示双语例句", "适用于明确标记译文的词典。", bilingual) { bilingual = it }
        OutlinedCard(Modifier.fillMaxWidth()) {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("阅读效果预览", style = MaterialTheme.typography.labelMedium)
                Text("serendipity", fontFamily = FontFamily.Serif, fontSize = 30.sp)
                Text("不期而遇的美好。\n每一个词，都是通向世界的一扇窗。",
                    fontSize = fontSize.sp, lineHeight = (fontSize * lineSpacing / 10f).sp)
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            TextButton(model::closeReadingPreferences) { Text("取消") }
            Button({
                model.saveReadingPreferences(JSONObject().put("fontSize", fontSize)
                    .put("lineSpacing", lineSpacing).put("preserveDictionaryStyle", preserveStyle)
                    .put("bilingualExamples", bilingual))
            }, enabled = !model.busy) { Text("保存阅读偏好") }
        }
    }
}

@Composable
private fun PreferenceOptions(label: String, options: List<Pair<Int, String>>, value: Int, update: (Int) -> Unit) {
    Text(label, style = MaterialTheme.typography.labelLarge)
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        for ((option, title) in options) {
            FilterChip(selected = value == option, onClick = { update(option) }, label = { Text(title) })
        }
    }
}

@Composable
private fun PreferenceToggle(title: String, description: String, checked: Boolean, update: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(title)
            Text(description, style = MaterialTheme.typography.bodySmall)
        }
        Switch(checked = checked, onCheckedChange = update)
    }
}
