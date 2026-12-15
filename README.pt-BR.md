<h1 align="center">DownTube</h1>

<p align="center">
  Uma ferramenta de linha de comando simples e rápida para baixar músicas, vídeos e playlists do YouTube, para Windows e Arch Linux.
</p>

<p align="center">
  <a href="README.md">English</a> | <a href="README.pt-BR.md">Português</a>
</p>

## Sobre

O DownTube é uma interface interativa de terminal construída sobre o binário oficial do `yt-dlp`. Ele baixa o binário na primeira execução e o mantém atualizado diariamente, então uma nova versão do DownTube nunca é necessária para corrigir extratores. Um provedor local de PO Token roda em segundo plano e libera resoluções acima de 360p, até 1080p e além.

O aplicativo é escrito em Rust. Em um terminal ele abre uma TUI compacta com menu, entrada de link, escolha de resolução, ações pós-download e progresso dentro da TUI; sem terminal (ou com `--box`) ele volta ao menu numerado em caixa Unicode.

## Recursos

- Baixar música como MP3 a 192 kbps.
- Baixar vídeos na resolução escolhida, de 144p até 1080p e além.
- Baixar playlists inteiras, organizadas em pastas numeradas.
- TUI compacta e centralizada, com spinner/barra de progresso e cancelamento por Ctrl+C.
- Resolver a exigência de PO Token do YouTube automaticamente, com um servidor local em segundo plano.
- Manter o `yt-dlp` atualizado automaticamente, uma vez por dia.
- Verificar ferramentas embutidas mais novas (ffmpeg, QuickJS-ng, bgutil-pot) ao iniciar e atualizá-las com uma barra de progresso quando houver uma release mais recente.
- Detectar automaticamente as pastas de música e de vídeo do usuário, em inglês ou português brasileiro.

## Requisitos

- Windows: nenhuma instalação é necessária. O único `downtube.exe` já contém um `ffmpeg` leve, QuickJS-ng (`qjs`), `bgutil-pot` e o plugin de PO Token; a primeira execução os extrai para a pasta de cache e baixa o `yt-dlp` (precisa de conexão com a internet). Nas execuções seguintes, releases mais novas dessas ferramentas são baixadas automaticamente antes do menu abrir.
- Arch Linux: `git` e as ferramentas de build usuais, incluindo o `cargo` do Rust, para rodar o `makepkg`. O pacote instala `ffmpeg`, `quickjs-ng`, o provedor de PO Token e o plugin vendorizado; o `yt-dlp` é baixado na primeira execução.
- Desenvolvimento: toolchain Rust estável. O DownTube não precisa de runtime Python.

### Nota para o Windows

O executável não tem assinatura comercial de código, então o SmartScreen do Windows pode mostrar um aviso de "editor desconhecido" na primeira execução. Isso é esperado para um binário não assinado. Para continuar, clique em **Mais informações** e depois em **Executar assim mesmo**.

## Instalação

No Arch Linux, clone o repositório e compile o pacote:

```bash
git clone https://github.com/Leandro-74/DownTube.git
cd DownTube
makepkg -si
```

No Windows:

1. Baixe o `downtube.exe` mais recente na página de [Releases](https://github.com/Leandro-74/DownTube/releases).
2. Execute o arquivo. A primeira execução extrai os helpers embutidos para a pasta de cache e baixa o `yt-dlp`; precisa de conexão com a internet.
3. Nada mais é necessário para instalar.

## Uso

No Arch Linux, execute:

```bash
downtube
```

No Windows, execute o `downtube.exe`. Em desenvolvimento, execute `cargo run --manifest-path rust/Cargo.toml --release`. Em um terminal a TUI se abre; sem TTY, ou com `--box` / `DOWNTUBE_UI=box`, o menu numerado em caixa se abre.

O menu tem quatro opções: música, playlist, vídeo e sair. Cole um link para iniciar um download.

### Primeira execução

1. No Windows, os helpers embutidos (`ffmpeg`, QuickJS-ng `qjs`, `bgutil-pot` e o plugin de PO Token) são extraídos uma vez para `~/.downtube/payload-<version>`. A cada execução, releases mais novas dessas ferramentas são baixadas e aplicadas antes do menu abrir.
2. O DownTube baixa o binário oficial do `yt-dlp` (cerca de 22,5 MB) para a sua pasta de cache.
3. Ele inicia o servidor local de PO Token em segundo plano. Nenhuma ação é necessária.
4. A partir daí, o `yt-dlp` verifica atualizações uma vez por dia, automaticamente.

As configurações não são guardadas em um arquivo de configuração. Os downloads vão para as suas pastas de música e de vídeo, ou para as pastas nomeadas pelas variáveis de ambiente `DOWNTUBE_MUSIC_DIR` e `DOWNTUBE_VIDEO_DIR`. A pasta de cache é `~/.downtube/` no Windows e `$XDG_CACHE_HOME/downtube/` (ou `~/.cache/downtube/`) no Linux.

### Opções

`--box` (ou `DOWNTUBE_UI=box`) força o menu numerado em caixa. As opções do menu são:

- **1 — Música**: baixa o áudio de um link como MP3.
- **2 — Playlist**: baixa cada item de uma playlist para uma pasta numerada.
- **3 — Vídeo**: lista as resoluções disponíveis de um link e baixa na escolhida.
- **0 — Sair**: fecha o aplicativo.

## Estrutura do projeto

```
DownTube/
├── PKGBUILD                 # definição do pacote do Arch
├── rust/                    # aplicação Rust (crate único)
│   ├── Cargo.toml           # definição do crate
│   ├── build.rs             # gerador opcional do payload embutido no Windows
│   ├── plugins/             # plugin de PO Token vendorizado do yt-dlp
│   ├── payload/             # binários auxiliares locais (gitignored)
│   ├── PILOT.md             # notas de implementação e distribuição
│   └── src/                 # main, cli, menu, tui, config, payload, update
├── docs/                    # arquitetura, status e armadilhas
└── .github/workflows/       # build Rust para release no Windows
```

## Como funciona

O wrapper Rust apenas monta os argumentos do `yt-dlp` e executa o binário. A TUI mantém o painel na tela enquanto threads de trabalho leem a saída do yt-dlp e desenham spinner/barra de progresso; o fallback em caixa herda o terminal. Para vídeos, ele primeiro pede os metadados ao `yt-dlp` (`-J`) para listar as alturas disponíveis. O YouTube exige um PO Token para resoluções acima de 360p; o DownTube inicia o servidor Rust `bgutil-pot` localmente na porta 4416 e passa o plugin Python vendorizado ao `yt-dlp` com `--plugin-dirs`. O `yt-dlp` também usa o QuickJS-ng (`qjs`) para resolver os desafios JavaScript do YouTube e o `ffmpeg` para muxar ou extrair o áudio. No Windows o executável de release embute os helpers leves e o plugin comprimidos, extrai na primeira execução e verifica releases mais novas das ferramentas a cada inicialização. Veja [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) para detalhes.

## Solução de problemas

- **Downloads limitados a 360p**: o servidor de PO Token não está rodando ou o plugin não foi carregado. Confira se o `bgutil-pot` está ao lado do aplicativo (ou no payload extraído) e então execute `yt-dlp -v` em um link e procure `pot` na saída para ver qual provedor foi selecionado.
- **O Windows bloqueia o executável**: o binário não é assinado. Clique em **Mais informações** e depois em **Executar assim mesmo**.
- **Um download falha com HTTP 403**: atualize o aplicativo. Builds antigos apontavam o `--plugin-dirs` para a pasta errada e o PO Token nunca carregava.

## Contribuindo

Encontrou um bug ou tem uma ideia? Abra uma [issue](https://github.com/Leandro-74/DownTube/issues) ou envie um pull request. Problemas de resolução e de PO Token são a área mais sensível; inclua a saída detalhada do `yt-dlp` descrita em Solução de problemas.

## Licença

Este projeto está sob a licença MIT. Veja o arquivo [LICENSE](LICENSE) para detalhes.
