# Especificação do produto

Baseada no roadmap técnico v1.1 de 23/12/2026.

## Visão

Klok é um aplicativo desktop de relógio e gerenciamento de tempo, com alarmes confiáveis, temporizadores, cronômetro e reprodução de músicas locais. A experiência é visualmente própria, minimalista e consistente; o núcleo técnico permanece independente da interface e do sistema operacional.

## Objetivos

- Relógio digital com data, fuso horário e preferências de exibição (12/24 h, segundos).
- Criar, editar, ativar, desativar e excluir múltiplos alarmes.
- Alarmes únicos e recorrentes por dias da semana, com snooze e fade-in.
- Reproduzir arquivos de áudio locais como som de alarme.
- Timers e cronômetro com voltas.
- Dados 100% locais, sem conta e sem internet obrigatória.
- Windows 11 e Linux no desktop; Android após estabilização desktop.

## Módulos

| Módulo | Escopo |
|---|---|
| Clock | Hora atual, data, formato 12/24 h, segundos opcionais, timezone local |
| Alarms | CRUD, únicos/recorrentes, snooze, título, som local, volume, fade-in |
| Timer | Contagem regressiva, pausar/retomar/cancelar, presets e alerta |
| Stopwatch | Iniciar/parar/resetar, voltas e parciais |
| Audio Library | Importar/indexar arquivos, metadados, busca, playlists, pré-escuta |
| Settings | Tema, formato de hora, inicialização, áudio padrão, preferências |
| System Integration | Autostart, bandeja, notificações e agendamento nativo |
| History | Registro local de disparos, snoozes, conclusões e falhas |

## Fora do escopo inicial

- Spotify, streaming, DRM ou serviços externos de música.
- Contas, login, sincronização em nuvem ou compartilhamento de alarmes.
- Servidor remoto, telemetria obrigatória ou analytics.
- iOS, watchOS e integração com dispositivos Apple.
- Automação residencial, IoT e assistentes virtuais.
- Despertar garantido de computador desligado ou hardware sem wake timer.

## Requisitos funcionais

### Relógio

- Hora e data local atualizadas conforme o relógio do sistema; nunca incrementar segundos artificialmente.
- Formato 12 h/24 h e exibir/ocultar segundos.
- Reagir a mudança de fuso e ajuste manual do relógio.

### Alarmes

- Título opcional, hora, recorrência e som.
- Único ou repetição em qualquer combinação de dias da semana.
- Ativar/desativar sem excluir; editar e excluir.
- Exibir próxima ocorrência; snooze configurável; desligar.
- Evitar disparo duplicado da mesma ocorrência.
- Persistir estado e reconstruir agendamentos após reinício do app ou do sistema.
- DST: horário inexistente desloca para frente preservando minutos; horário ambíguo usa a primeira ocorrência (ADR-009).
- Arquivo de áudio ausente: fallback configurado + aviso.

### Áudio e biblioteca

- Selecionar arquivo local por alarme; pré-escutar sem alterar o alarme.
- Volume por alarme e geral; fade-in configurável; interromper ao desligar.
- Tratar arquivo removido, formato inválido, dispositivo indisponível e falha de decodificação.
- Não bloquear a UI durante leitura/indexação/reprodução.
- Biblioteca: adicionar arquivo/pasta; caminho canônico, metadados, duração, disponibilidade.
- Não mover nem apagar arquivos sem confirmação; remover referência sem apagar arquivo.
- Detectar arquivo ausente e oferecer relink; playlists locais e busca.
- Formatos alvo: WAV, MP3, FLAC, OGG/Vorbis (validados por build).

### Timer e cronômetro

- Timer: duração, iniciar/pausar/retomar/cancelar/reiniciar, múltiplos timers com limite configurável.
- Medição por relógio monotônico e reconciliação após suspensão/retomada.
- Cronômetro: voltas e tempos parciais; estado sobrevive a mudanças de tela; persistência de timers ativos opcional.

## Critérios de aceite transversais

| Cenário | Critério |
|---|---|
| Reabrir app | Alarmes e preferências continuam presentes |
| Reiniciar SO | Reconstrói próximos agendamentos e informa limitações/permissões |
| Alterar relógio | Recalcula próximas ocorrências sem duplicação |
| Dois alarmes simultâneos | Política de concorrência de áudio aplicada e comunicada |
| Arquivo removido | Alarme não trava; fallback e aviso aplicados |
| Sem permissão | Estado visível na UI com instrução de correção |
| Offline | Relógio, alarmes, timer, cronômetro e biblioteca local continuam utilizáveis |

## Interface e experiência

- Direção visual: monocromática, limpa e funcional; superfícies escuras, tipografia forte para o horário, animações discretas.
- Navegação planejada: Clock/Home, Alarms, Alarm editor, Timer, Stopwatch, Library, Settings.
- Estados obrigatórios: empty, loading, permission, unavailable, error e active alarm.
- Responsiva desde desktop, sem assumir que uma janela reduzida equivale a uma boa UI Android.
- Acessibilidade: teclado e foco visível, contraste, não depender só de cor, alvos de toque adequados, escala de fonte, leitores de tela e movimento reduzido.

## Segurança, privacidade e dados

- Funcionalidades principais sem rede.
- Não enviar nomes, caminhos ou metadados de músicas a serviços externos.
- Não executar arquivos do usuário; apenas ler/decodificar formatos suportados.
- Não apagar/mover originais sem confirmação explícita.
- Logs sem conteúdo de áudio e sem caminhos completos quando não forem necessários.
- Diretório de dados por plataforma via APIs do sistema.
- Exportação/importação versionada; backup não inclui arquivos de música por padrão.
- Backup antes de migrations destrutivas; banco corrompido é preservado com diagnóstico.

## Comunicação de confiabilidade

A UI deve exibir status por plataforma: agendamento nativo ativo, fallback em processo, permissão ausente, wake não suportado ou capacidade desconhecida. Evitar rótulos como “alarme garantido”. O usuário precisa entender se o app deve continuar em execução e se o computador precisa estar acordado.
