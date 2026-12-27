# WhatsApp Lite

Launcher desktop leve para o WhatsApp Web (Tauri v2 + WebView2, Windows). Ele roda a página oficial e liga os sinais dela (mensagens, não lidas) às APIs nativas do Windows e do WinRust.

## Language

### Não lidas

**Contador de não lidas**:
O número de conversas não lidas que o app exibe. Quem decide esse valor é o **Bridge**: ele usa as próprias heurísticas e não confia no "(N)" que o WhatsApp Web escreve no título.
_Avoid_: unread badge (para o número), count, contagem do título

**Badge**:
A forma como o **Contador de não lidas** aparece fora da página: o overlay vermelho na barra de tarefas, o pedido de atenção da janela e a propriedade `WinRustBadge` publicada para o WinRust. Um contador gera exatamente um estado de Badge.
_Avoid_: overlay (é só uma das três saídas), ícone

**Bridge**:
O script injetado no WhatsApp Web. Ele troca a `Notification` da página por notificações nativas e calcula o **Contador de não lidas**.
_Avoid_: init script, JS injetado, shim

### Janela

**Janela principal**:
A única janela WebView2 do app, que carrega o WhatsApp Web. Ela sempre está em um destes estados: **Visível**, **Oculta** ou **Hibernada**.
_Avoid_: main, webview, janela "main"

**Oculta**:
A Janela principal existe mas não aparece na tela. Fechar no X só esconde a janela; o WebView2 continua rodando e consumindo RAM, e as notificações continuam chegando.
_Avoid_: minimizada, fechada

**Hibernada**:
A Janela principal foi destruída e o processo WebView2 morreu; só o tray continua vivo. A sessão do WhatsApp fica salva em disco. Não chegam notificações e o **Badge** fica zerado. Só acontece por ação explícita no tray.
_Avoid_: fechada, suspensa, dormindo

**Recarregar**:
Hibernar e em seguida mostrar a janela de novo, assim que a destruição for confirmada. Serve para devolver a RAM sem o usuário precisar sair do app.
_Avoid_: reload da página, refresh

**Teto de memória**:
O limite do heap JavaScript do WebView2. Começa em 256 MB e só sobe, um degrau por vez (512, 1024, 2048), quando a página morre por falta de memória. O valor aprendido fica salvo em `heap-cap-mb.txt`.
_Avoid_: limite de RAM (não limita o processo inteiro), reserva

**Recuperação**:
Recriar a Janela principal depois que a página morre, no mesmo lugar e no mesmo estado (**Visível** ou **Oculta**). Se faltou memória, sobe o **Teto de memória** antes. Sem degrau para subir, desiste após 3 reinícios em 5 minutos.
_Avoid_: Recarregar (é ação do usuário), restart

### Atualização

**Release**:
Uma GitHub Release estável (não pre-release) do repositório. Ela é válida só se trouxer `whatsapp-rust.exe` e `SHA256SUMS.txt`.
_Avoid_: versão (para o artefato), build, tag

**Plano de atualização**:
O resultado de comparar a **Release** mais recente com a versão em execução. É sempre um de três: em dia, Release sem o executável, ou atualização disponível. Não acessa rede nem disco.
_Avoid_: check, verificação

**Troca do executável**:
O processo que coloca no lugar do app o executável baixado e com hash conferido: grava `.new`, renomeia o atual para `.old`, ativa o novo e desfaz tudo se algum passo falhar. Os arquivos `.old` e `.new` que sobrarem são apagados na próxima inicialização.
_Avoid_: install, patch, self-update

## Flagged ambiguities

- O título "(N) WhatsApp" pode ter sido escrito por duas fontes: pelo próprio WhatsApp Web ou pelo **Bridge**. Só o valor do **Bridge** é o **Contador de não lidas**. Resolução: o Bridge termina o título com U+2063 (separador invisível); um título sem esse marcador é nativo e o Rust o ignora.

## Example dialogue

> **Dev:** O WhatsApp mostrou "(3)" no título, mas o Badge está em 5. Isso é bug?
> **Especialista:** Não. O Contador de não lidas vem do Bridge, que soma fontes que o título nativo não pega. O Badge só reflete o contador.
> **Dev:** E se eu Hibernar com o Badge em 5?
> **Especialista:** O Badge vai a zero: sem a Janela principal não existe Bridge rodando, então não existe contador. Já fechar no X só deixa a janela Oculta, e aí o Badge continua atualizando.
