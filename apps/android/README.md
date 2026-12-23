# Klok Android (fase futura)

Este diretório será criado na Fase 8, depois do release desktop estável.

Escopo previsto:

- Tauri 2 mobile + bridge nativa Kotlin para `AlarmManager` e permissões de alarmes exatos.
- `BOOT_COMPLETED` para reconstruir alarmes persistidos.
- `NotificationChannel` e política de notificações de alta prioridade.
- Reprodução em segundo plano/foreground service conforme regras do Android.
- Testes em aparelho físico: Doze, App Standby, restrições de fabricante, reboot e revogação de permissões.
- Uso de URIs do Storage Access Framework em vez de caminhos absolutos para arquivos de mídia.

iOS está explicitamente fora do escopo do produto.
