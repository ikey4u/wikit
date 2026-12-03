package com.zhqli.wikit

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

@Composable
internal fun FolioSettingsPages(model: ReaderModel) {
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(12.dp)) {
        when (model.page) {
            "Settings" -> {
                SettingsRow("外观与主题", "跟随系统、浅色、深色") { model.page = "Appearance" }
                SettingsRow("阅读偏好", "字号、行距与词典样式", model::editReadingPreferences)
                SettingsRow("服务器连接", "管理远程词典来源") { model.openSource("Connect", returnPage = "Settings") }
                SettingsRow("关于 Wikit", "版本、协议与项目说明") { model.page = "About" }
            }
            "Appearance" -> {
                Text("显示模式", fontWeight = FontWeight.Medium)
                val active = model.snapshot.optString("appearance", "system")
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for ((value, label) in listOf("system" to "跟随系统", "light" to "浅色", "dark" to "深色")) {
                        FilterChip(active == value, { model.mutate("appearance", "appearance" to value) },
                            label = { Text(label) }, enabled = !model.busy)
                    }
                }
                val hasEntry = (model.entry?.optInt("count") ?: 0) > 0
                val hasHistory = model.snapshot.rows("history").isNotEmpty()
                OutlinedButton(model::previewNightEntry, enabled = !model.busy && (hasEntry || hasHistory)) {
                    Text("预览夜间词条")
                }
                TextButton({ model.page = "Settings" }) { Text("返回设置") }
            }
            "About" -> {
                val context = LocalContext.current
                val version = context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()
                val links = LocalUriHandler.current
                Text("本地优先的词典工具", color = MaterialTheme.colorScheme.onSurfaceVariant)
                for ((label, value) in listOf("版本" to version, "平台" to "Android",
                    "词典格式" to "Wikit、MDX、StarDict、DICT、XDXF", "数据位置" to "当前设备本地", "开源协议" to "MIT")) {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text(label, modifier = Modifier.weight(1f), fontWeight = FontWeight.Medium)
                        Text(value, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
                HorizontalDivider()
                TextButton({ links.openUri("https://github.com/ikey4u/wikit") }) { Text("项目主页") }
                TextButton({ model.page = "Settings" }) { Text("返回设置") }
            }
        }
    }
}

@Composable
private fun SettingsRow(title: String, detail: String, navigate: () -> Unit) {
    OutlinedCard(onClick = navigate, modifier = Modifier.fillMaxWidth()) {
        Row(Modifier.fillMaxWidth().padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(title, fontWeight = FontWeight.Medium)
                Text(detail, style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            Text("→", color = MaterialTheme.colorScheme.primary)
        }
    }
}
