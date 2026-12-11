# `src/services/` — Persistence, Secrets & AI HTTP Clients

Handles all external I/O: local project storage, Windows DPAPI encrypted secret storage, and multi-provider AI HTTP requests.

## Files

- **`mod.rs`**: Exports `ai`, `secure_store`, `storage`.
- **`storage.rs`**: Local disk manager (`LocalStorage`) storing projects, `.tex`/image assets, version snapshots, and `AppSettings` JSON under the user's local app data directory. Also holds `EXAMPLE_MAIN_TEX`, `BLANK_MAIN_TEX`, and `generate_diagram_jpeg`.
- **`secure_store.rs`**: Encrypted API key vault (`SecureStore`, `SecretVault`) backed by Windows DPAPI (`CryptProtectData` / `CryptUnprotectData` via `protect_bytes` / `unprotect_bytes`). Keeps each `AiProvider`'s API key encrypted independently on disk.
- **`ai.rs`**: Multi-provider AI client over WinHTTP supporting **Gemini**, **OpenAI**, **Anthropic**, and **Ollama**:
  - Request/response builders & parsers: `build_gemini_request_body`, `build_openai_request_body`, `build_anthropic_request_body`, `parse_*_response`.
  - Model discovery & validation: `fetch_available_models`, `parse_*_models_response`, `parse_ollama_tags_response`, `validate_model_name`, `DiscoveredModel`.
  - Execution & diagnostics: `send_ai_chat`, `send_ai_latex_edit`, `test_ai_connection`, `parse_http_url`, `format_winhttp_code`, `AiChatRequest`, `AiDocumentContext`, `HttpTimeouts`.

## Security Invariants

- **Never persist plaintext API keys** in `settings.json` or project files (`storage::tests::settings_roundtrip_never_writes_api_key` enforces this). All provider secrets MUST go through `SecureStore`.
- **URL validation**: Always validate custom/Ollama base URLs via `parse_http_url` before issuing WinHTTP calls.

## Maintenance Rule

Update this `AGENTS.md` (and `src/AGENTS.md` if modules change) whenever files or storage/AI contracts change in `src/services/`.
