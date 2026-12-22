//! strila-mcp: MCP-сервер STRILA для ШІ-клієнтів (Claude Desktop, Claude Code тощо) через stdio.
//! Дає читати історію записів і транскриптів та живий транскрипт і переклад; нічого не змінює.
//!
//! Підключення в Claude Code:  claude mcp add strila -- /шлях/до/strila-mcp
//! У Claude Desktop: mcpServers.strila.command = шлях до strila-mcp(.exe)
fn main() {
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("strila-mcp {}", strila::config::APP_VERSION);
        return;
    }
    strila::mcp::Server::from_settings().run_stdio();
}
