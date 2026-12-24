# Сообщать версию установленного сервера в MCP initialize

[Задача](../tasks/2026_12_10_mcp-version.md).

1. Брать версию сборки из источника, доступного и в исходном дереве, и после установки. Сохранить независимое версионирование MCP protocolVersion.
2. Проверить ответ initialize для исходной и бинарной установок и согласованность с опубликованной версией.

## Где начать и как проверить

Начать с mcp/kolira_profile_mcp.py::KoliraMcpServer.handle, scripts/install-kolira.sh и tests/test_mcp_workflow.py в gui/qt-app.

Сравнить serverInfo.version в ответе initialize с версией текущего комплекта. Проверить раскладку файлов установленного сервера перед выбором источника: путь к VERSION в checkout может отсутствовать в установленной копии. Сохранить работу initialize при временной недоступности CLI. Не дублировать литерал версии в тесте.

Целевой прогон из корня репозитория после добавления регрессионного сценария:

```bash
cd gui/qt-app && QT_QPA_PLATFORM=offscreen uv run --project . --extra dev pytest -q tests/test_mcp_workflow.py
```
