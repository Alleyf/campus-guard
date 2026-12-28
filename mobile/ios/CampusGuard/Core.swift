import Foundation

/// Swift 侧桥接：通过 C ABI 调用与 Android / 桌面端共享的 Rust campus-core
final class Core {
    static let shared = Core()

    private init() {
        let docs = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSTemporaryDirectory())
        docs.path.withCString { cg_init($0) }
    }

    @discardableResult
    func call(_ method: String, _ payload: String = "{}") -> [String: Any] {
        let raw = method.withCString { m in
            payload.withCString { p in cg_call(m, p) }
        }
        defer {
            if let raw { cg_free(raw) }
        }
        guard let raw,
              let text = String(cString: raw, encoding: .utf8),
              let data = text.data(using: .utf8),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            return ["ok": false, "error": "核心返回解析失败"]
        }
        return obj
    }

    func call(_ method: String, _ payload: [String: Any]) -> [String: Any] {
        let data = try? JSONSerialization.data(withJSONObject: payload)
        let text = data.flatMap { String(data: $0, encoding: .utf8) } ?? "{}"
        return call(method, text)
    }

    var lastError: String {
        "核心调用失败，请检查网络或配置"
    }
}
