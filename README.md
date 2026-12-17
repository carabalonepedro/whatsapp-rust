# WhatsApp Lite (`whatsapp-rust`)

Launcher desktop leve para o WhatsApp Web em **Rust + Tauri v2**, com contenção de RAM do WebView2 e modo de hibernação na bandeja do sistema.

## Recursos
- **Limites de memória no WebView2:** heap V8 limitado a 256 MB (`--max-old-space-size=256`), cache de disco/mídia reduzido e limite de processo de renderização.
- **Bandeja do sistema (System Tray):** fechar a janela no `X` minimiza para a bandeja sem perder notificações.
- **Hibernar (liberar RAM):** destrói o WebView e mantém só o processo Rust na bandeja (~15 MB de RAM). Clique no ícone para reabrir mantendo sua sessão logada.
- **Recarregar (limpar memória):** recria o WebView do zero para limpar vazamentos de RAM acumulados.

## Download
Baixe o executável standalone `whatsapp-rust.exe` na aba **Releases** deste repositório — não requer instalação.

## Build local
```powershell
cargo build --release
```
