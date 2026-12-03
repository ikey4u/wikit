package com.zhqli.wikit

import android.app.Application
import android.net.Uri
import android.provider.OpenableColumns
import java.nio.file.Files
import org.json.JSONArray
import androidx.compose.runtime.*
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File

object DictionaryService {
    init { System.loadLibrary("wikit_mobile") }
    external fun request(root: String, payload: String): String

    fun call(root: File, action: String, vararg args: Pair<String, Any>): JSONObject {
        val input = JSONObject().put("action", action)
        args.forEach { (key, value) -> input.put(key, value) }
        val result = JSONObject(request(root.path, input.toString()))
        check(!result.has("error")) { result.optString("error") }
        return result
    }
}

fun JSONObject.rows(key: String): List<JSONObject> {
    val array = optJSONArray(key) ?: return emptyList()
    return List(array.length()) { array.getJSONObject(it) }
}

class ReaderModel(app: Application, private val root: File) : AndroidViewModel(app) {
    constructor(app: Application) : this(app, File(app.filesDir, "nsh/com.zhqli.wikit"))
    var snapshot by mutableStateOf(JSONObject()); private set
    var entry by mutableStateOf<JSONObject?>(null); private set
    var preview by mutableStateOf<JSONObject?>(null); private set
    var dictionaryDetails by mutableStateOf<JSONObject?>(null); private set
    var importedBook by mutableStateOf<JSONObject?>(null); private set
    var importProgress by mutableStateOf<JSONObject?>(null); private set
    var importStatistics by mutableStateOf<JSONObject?>(null); private set
    var importAddress by mutableStateOf("")
    var importNames by mutableStateOf<List<String>>(emptyList()); private set
    private var pendingImport = emptyList<Uri>()
    private var importRetryPage = "ImportFile"
    var page by mutableStateOf("Search")
    var query by mutableStateOf("")
    var notes by mutableStateOf("")
    var noteTitle by mutableStateOf("")
    var noteText by mutableStateOf("")
    var openedNoteId by mutableStateOf<Int?>(null); private set
    private var noteEntry: JSONObject? = null
    private var noteReturn = "Notes"
    private var readingReturn = "Library"
    val wordNote: JSONObject? get() = snapshot.rows("wordNotes").firstOrNull { it.getInt("id") == openedNoteId }
    var selected by mutableStateOf(""); private set
    var busy by mutableStateOf(false); private set
    var message by mutableStateOf("")
    var failedLookupServer by mutableStateOf<String?>(null); private set
    private val trail = mutableListOf<JSONObject>()
    var position by mutableIntStateOf(-1); private set
    val canAdvance get() = position < trail.lastIndex

    init { perform { applySnapshot(call("snapshot")); notes = snapshot.optString("notes") } }

    private fun perform(block: suspend () -> Unit) {
        if (busy) return
        busy = true
        message = ""
        viewModelScope.launch {
            try { block() } catch (e: Exception) { message = e.localizedMessage ?: "Request failed" }
            finally { busy = false }
        }
    }
    private suspend fun call(action: String, vararg args: Pair<String, Any>) =
        withContext(Dispatchers.IO) { DictionaryService.call(root, action, *args) }

    private fun applySnapshot(value: JSONObject) {
        snapshot = value
        val books = value.rows("dictionaries")
        selected = value.optString("selected").takeIf { id -> books.any { it.getString("id") == id } }
            ?: books.firstOrNull()?.getString("id").orEmpty()
        if (entry != null && books.none { it.getString("id") == entry?.optString("dictionary") }) entry = null
        value.optJSONArray("errors")?.let { if (it.length() > 0) message = it.getString(0) }
    }
    private suspend fun lookup(book: String, word: String, exact: Boolean = false) {
        failedLookupServer = null
        val next = try {
            call(if (exact) "lookupHeadword" else "lookup", "dictionary" to book, "word" to word.trim())
        } catch (error: Exception) {
            val remote = snapshot.rows("dictionaries").firstOrNull { it.optString("id") == book && !it.isNull("server") }
            if (remote == null) throw error
            failedLookupServer = remote.getString("server")
            entry = null
            query = word
            page = "Search"
            return
        }
        while (trail.lastIndex > position) trail.removeAt(trail.lastIndex)
        trail.add(next)
        if (trail.size > 50) trail.removeAt(0)
        show(trail.lastIndex)
        applySnapshot(call("snapshot"))
    }
    private fun show(index: Int) {
        failedLookupServer = null
        position = index
        entry = trail[index]
        query = trail[index].getString("word")
        selected = trail[index].getString("dictionary")
        page = "Search"
    }
    fun browse(index: Int) { if (!busy && index in trail.indices) show(index) }
    fun search(book: String = selected, word: String = query, exact: Boolean = false) = perform { lookup(book, word, exact) }
    fun choose(id: String) = perform {
        page = "Search"
        if (id == selected) return@perform
        val word = query.trim().takeIf { (entry != null || failedLookupServer != null) && it.isNotEmpty() }
        call("select", "dictionary" to id)
        selected = id
        entry = null
        word?.let { lookup(id, it) }
    }
    fun clear() {
        entry = null
        failedLookupServer = null
        query = ""
    }
    fun clearHistory() = perform {
        call("clearHistory")
        applySnapshot(call("snapshot"))
        page = "History"
    }
    fun mutate(action: String, vararg args: Pair<String, Any>) = perform {
        val result = call(action, *args)
        applySnapshot(if (result.has("dictionaries")) result else call("snapshot"))
        if (action == "saveNotes") message = "Notes saved"
    }
    fun showDictionary(id: String) = perform {
        dictionaryDetails = call("dictionaryDetails", "dictionary" to id)
        page = "DictionaryDetails"
    }
    fun removeDictionarySource(id: String) = perform {
        applySnapshot(call("removeDictionarySource", "dictionary" to id))
        trail.clear()
        position = -1
        dictionaryDetails = null
        page = "Library"
    }
    fun showNote(id: Int) {
        openedNoteId = id
        page = "NoteDetail"
    }
    fun editNote(note: JSONObject? = null, linkCurrent: Boolean = false) {
        val current = entry?.takeIf { linkCurrent && it.optInt("count") > 0 }?.let {
            JSONObject().put("dictionary", it.getString("dictionary")).put("word", it.getString("word"))
        }
        val match = note ?: current?.let { bookmark ->
            snapshot.rows("wordNotes").firstOrNull { candidate ->
                candidate.optJSONObject("entry")?.let {
                    it.optString("dictionary") == bookmark.optString("dictionary") &&
                        it.optString("word") == bookmark.optString("word")
                } == true
            }
        }
        noteReturn = page
        openedNoteId = match?.getInt("id")
        noteEntry = match?.optJSONObject("entry") ?: current
        noteTitle = match?.getString("title") ?: current?.optString("word").orEmpty()
        noteText = match?.getString("text").orEmpty()
        page = "NoteEditor"
    }
    fun cancelNote() { page = noteReturn }
    fun saveWordNote() = perform {
        val args = mutableListOf<Pair<String, Any>>("title" to noteTitle, "text" to noteText)
        openedNoteId?.let { args.add("id" to it) }
        noteEntry?.let { args.add("entry" to it) }
        val note = call("saveWordNote", *args.toTypedArray())
        applySnapshot(call("snapshot"))
        showNote(note.getInt("id"))
    }
    fun editReadingPreferences() {
        readingReturn = if (page == "Settings") page else "Library"
        page = "ReadingPreferences"
    }
    fun closeReadingPreferences() { page = readingReturn }
    fun saveReadingPreferences(preferences: JSONObject) = perform {
        call("saveReadingPreferences", "preferences" to preferences)
        applySnapshot(call("snapshot"))
        closeReadingPreferences()
    }
    fun previewNightEntry() = perform {
        call("appearance", "appearance" to "dark")
        applySnapshot(call("snapshot"))
        if ((entry?.optInt("count") ?: 0) == 0) {
            val recent = snapshot.rows("history").firstOrNull()
            if (recent != null) lookup(recent.getString("dictionary"), recent.getString("word"))
        }
        page = "Search"
    }
    fun openPreview(path: String) = perform { preview = call("preview", "path" to path) }
    fun previewWord(word: String, diagnostics: Boolean) = perform {
        preview = call("previewLookup", "dictionary" to selected, "word" to word, "diagnostics" to diagnostics)
    }
    fun clearPreview() { preview = null; message = "" }
    private suspend fun finishImport(action: suspend () -> JSONObject) {
        importedBook = null
        importProgress = null
        importStatistics = null
        importRetryPage = if (page == "Download") "Download" else "ImportFile"
        page = "ImportProgress"
        val watch = viewModelScope.launch {
            while (true) {
                delay(100)
                importProgress = runCatching { call("importProgress").optJSONObject("progress") }.getOrNull()
            }
        }
        try {
            val result = action()
            applySnapshot(result)
            val id = result.optString("importedDictionary")
            importedBook = result.rows("dictionaries").firstOrNull { it.getString("id") == id }
            importStatistics = result.optJSONObject("importStatistics")
            importAddress = ""
            if (page == "ImportProgress") page = "ImportSuccess"
        } catch (error: Exception) {
            if (page == "ImportProgress") page = "ImportError"
            throw error
        } finally {
            watch.cancel()
        }
    }
    fun retryImport() { message = ""; page = importRetryPage }
    fun importFrom(address: String) = perform { finishImport { call("import", "source" to address) } }
    fun connect(address: String) = perform {
        applySnapshot(call("addSource", "source" to address))
        importAddress = ""
        page = if (sourceReturn == "Settings") "Settings" else "Library"
    }
    fun prepareImport(uris: List<Uri>) = perform {
        val app = getApplication<Application>()
        importNames = withContext(Dispatchers.IO) { uris.map { filename(app, it) } }
        pendingImport = uris
    }
    private var sourceReturn = "AddSource"

    fun openSource(destination: String, returnPage: String = "AddSource") {
        if (page != destination) importAddress = ""
        sourceReturn = returnPage
        page = destination
    }
    fun cancelSource() { page = sourceReturn }
    fun importPrepared() {
        if (pendingImport.isNotEmpty()) importFiles(pendingImport)
    }
    private fun filename(app: Application, uri: Uri): String =
        app.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        } ?: error("无法读取词典文件名")

    fun importFiles(uris: List<Uri>) = perform {
        finishImport { copyAndImportFiles(uris) }
        pendingImport = emptyList()
        importNames = emptyList()
    }
    private suspend fun copyAndImportFiles(uris: List<Uri>): JSONObject {
        val app = getApplication<Application>()
        return withContext(Dispatchers.IO) {
            val directory = Files.createTempDirectory(app.cacheDir.toPath(), "dictionary-").toFile()
            try {
                val paths = JSONArray()
                var remaining = 512L * 1024 * 1024
                for (uri in uris) {
                    val name = filename(app, uri)
                    require(name.isNotBlank() && name != "." && name != ".." && name == File(name).name) { "Invalid filename" }
                    val file = File(directory, name)
                    require(file.createNewFile()) { "Duplicate filename" }
                    requireNotNull(app.contentResolver.openInputStream(uri)).use { input ->
                        file.outputStream().use { output ->
                            val buffer = ByteArray(DEFAULT_BUFFER_SIZE)
                            while (true) {
                                val count = input.read(buffer)
                                if (count < 0) break
                                remaining -= count
                                require(remaining >= 0) { "Dictionary exceeds 512 MiB" }
                                output.write(buffer, 0, count)
                            }
                        }
                    }
                    paths.put(file.path)
                }
                DictionaryService.call(root, "importFiles", "paths" to paths)
            } finally { directory.deleteRecursively() }
        }
    }
}
