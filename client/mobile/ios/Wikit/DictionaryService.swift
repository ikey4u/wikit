import Foundation

struct Book: Decodable, Identifiable {
  let id: String
  let name: String
  let server: String?
}

struct Bookmark: Decodable, Hashable {
  let word: String
  let dictionary: String
}

struct Catalog: Decodable {
  var dictionaries: [Book] = []
  var selected = ""
  var favorites: [Bookmark] = []
  var history: [Bookmark] = []
  var sources: [String] = []
  var errors: [String] = []
  var notes = ""
  var appearance = "system"
}

struct Document: Decodable, Equatable {
  let html: String
  let baseUrl: String
  var word: String?
  var dictionary: String?
  var count: Int?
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
