import Foundation

struct Book: Decodable, Identifiable {
  let id: String
  let name: String
  let server: String?
}

struct DictionaryDetails: Decodable {
  let id: String
  let name: String
  let server: String?
  let filename: String?
  let format: String?
  let language: String?
  let companions: [String]
  let sourceCount: Int
}

struct Bookmark: Codable, Hashable {
  let word: String
  let dictionary: String
}

struct WordNote: Decodable, Identifiable {
  let id: UInt32
  let title: String
  let text: String
  let entry: Bookmark?
}

struct ReadingPreferences: Codable, Equatable {
  var fontSize = 17
  var lineSpacing = 18
  var preserveDictionaryStyle = true
  var bilingualExamples = true
}

enum ImportPhase: String, Decodable {
  case checkingFiles, readingIndex, checkingIndex, registering
}

struct ImportProgress: Decodable {
  let phase: ImportPhase
  let checkedWords: Int
  let totalWords: Int?
}

struct ImportStatus: Decodable {
  let progress: ImportProgress?
}

struct ImportStatistics: Decodable {
  let indexedWords: Int
  let bytes: Int64
  let companionFiles: Int
  let audioArchives: Int
  let archivedAudio: Int
  let looseAudio: Int
  let embeddedCssBytes: Int64
  let embeddedJsBytes: Int64
}

struct Catalog: Decodable {
  var dictionaries: [Book] = []
  var selected = ""
  var favorites: [Bookmark] = []
  var history: [Bookmark] = []
  var sources: [String] = []
  var importedDictionary: String?
  var importStatistics: ImportStatistics?
  var errors: [String] = []
  var notes = ""
  var wordNotes: [WordNote] = []
  var reading = ReadingPreferences()
  var appearance = "system"
}

struct Document: Decodable, Equatable {
  let html: String
  let baseUrl: String
  var word: String?
  var dictionary: String?
  var count: Int?
  var candidates: [LookupCandidate]?
}

struct LookupCandidate: Decodable, Equatable, Identifiable {
  let word: String
  let excerpt: String
  var id: String { word }
}

struct ServiceFailure: LocalizedError {
  let errorDescription: String?
  init(_ message: String) { errorDescription = message }
}

struct DictionaryService {
  let root: URL
  func request<T: Decodable>(_ action: String, _ arguments: [String: Any] = [:], as type: T.Type)
    throws -> T
  {
    var fields = arguments
    fields["action"] = action
    let data = try JSONSerialization.data(withJSONObject: fields)
    let json = String(decoding: data, as: UTF8.self)
    guard let raw = wikit_request(root.path, json) else {
      throw ServiceFailure("Invalid dictionary request")
    }
    defer { wikit_string_free(raw) }
    let output = Data(String(cString: raw).utf8)
    if let failure = try? JSONDecoder().decode([String: String].self, from: output),
      let message = failure["error"]
    {
      throw ServiceFailure(message)
    }
    return try JSONDecoder().decode(type, from: output)
  }
}
