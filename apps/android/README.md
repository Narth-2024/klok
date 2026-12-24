# Klok Android (fase futura — bloqueada neste ambiente)

Este diretório será criado na Fase 8, depois do release desktop estável. **Bloqueio atual:** a máquina de desenvolvimento não possui Android SDK/NDK, `adb`/`sdkmanager`, Gradle, `JAVA_HOME` configurado nem `rustup` com targets Android; apenas o `java` do sistema está instalado. Sem essas ferramentas o build/teste Android não pode ser gerado nem validado.

Escopo previsto:

- Tauri 2 mobile + bridge nativa Kotlin para `AlarmManager` e permissões de alarmes exatos.
- `BOOT_COMPLETED` para reconstruir alarmes persistidos.
- `NotificationChannel` e política de notificações de alta prioridade.
- Reprodução em segundo plano/foreground service conforme regras do Android.
- Testes em aparelho físico: Doze, App Standby, restrições de fabricante, reboot e revogação de permissões.
- Uso de URIs do Storage Access Framework em vez de caminhos absolutos para arquivos de mídia.

iOS está explicitamente fora do escopo do produto.
