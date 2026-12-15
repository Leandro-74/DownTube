<h1 align="center">DownTube</h1>

<p align="center">
  Uma ferramenta de linha de comando simples e rápida para baixar músicas, vídeos e playlists do YouTube, para Windows e Arch Linux.
</p>

<p align="center">
  <a href="https://github.com/Leandro-74/DownTube">English</a> | <a href="README.pt-BR.md">Português</a>
</p>

## Sobre

O DownTube é um menu interativo de terminal construído sobre o binário oficial do `yt-dlp`. Ele baixa o binário na primeira execução e o mantém atualizado diariamente, então uma nova versão do DownTube nunca é necessária para corrigir extratores. Um provedor local de PO Token roda em segundo plano e libera resoluções acima de 360p, até 1080p e além.

## Recursos

- Baixar música como MP3 a 192 kbps.
- Baixar vídeos na resolução escolhida, de 144p até 1080p e além.
- Baixar playlists inteiras, organizadas em pastas numeradas.
- Resolver a exigência de PO Token do YouTube automaticamente, com um servidor local em segundo plano.
- Manter o `yt-dlp` atualizado automaticamente, uma vez por dia.
- Detectar automaticamente as pastas de música e de vídeo do usuário, em inglês ou português brasileiro.

## Requisitos

- Windows: nenhuma instalação é necessária. A primeira execução precisa de conexão com a internet.
- Arch Linux: `git` e as ferramentas de build usuais para rodar o `makepkg`. O pacote instala `ffmpeg`, `deno` e o provedor de PO Token; o `yt-dlp` é baixado na primeira execução.
- Desenvolvimento: Python 3.12 ou superior. Não há dependências Python. A primeira execução precisa de conexão com a internet para baixar o `yt-dlp`.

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
2. Execute o arquivo. A primeira execução baixa o `yt-dlp` e precisa de conexão com a internet.
3. O executável já vem com `ffmpeg`, `bgutil-pot` e o plugin de PO Token. Nada mais é necessário.

## Uso

No Arch Linux, execute:

```bash
downtube
```

No Windows, execute o `downtube.exe`. Em desenvolvimento, execute `python3 main.py` a partir da pasta `src/downtube/`. Um menu numerado se abre com quatro opções: música, playlist, vídeo e sair. Cole um link para iniciar um download.

### Primeira execução

1. O DownTube baixa o binário oficial do `yt-dlp` (cerca de 22,5 MB) para a sua pasta de cache.
2. Ele inicia o servidor local de PO Token em segundo plano. Nenhuma ação é necessária.
3. A partir daí, o `yt-dlp` verifica atualizações uma vez por dia, automaticamente.

As configurações não são guardadas em um arquivo de configuração. Os downloads vão para as suas pastas de música e de vídeo, ou para as pastas nomeadas pelas variáveis de ambiente `DOWNTUBE_MUSIC_DIR` e `DOWNTUBE_VIDEO_DIR`. A pasta de cache é `~/.downtube/` no Windows e `$XDG_CACHE_HOME/downtube/` (ou `~/.cache/downtube/`) no Linux.

### Opções

O DownTube não tem flags de linha de comando. As opções do menu são:

- **1 — Música**: baixa o áudio de um link como MP3.
- **2 — Playlist**: baixa cada item de uma playlist para uma pasta numerada.
- **3 — Vídeo**: lista as resoluções disponíveis de um link e baixa na escolhida.
- **0 — Sair**: fecha o aplicativo.

## Estrutura do projeto

```
DownTube/
├── downtube                 # script lançador do Arch Linux
├── PKGBUILD                 # definição do pacote do Arch
├── src/downtube/
│   ├── main.py              # ponto de entrada
│   ├── cli.py               # loop principal e ações de download
│   ├── menu.py              # desenho do menu no terminal
│   ├── console.py           # ajuste da janela do console no Windows
│   ├── config.py            # descoberta de binários, atualizações, argumentos do yt-dlp
│   └── yt-dlp-plugins/      # plugin de PO Token vendorizado do yt-dlp
├── rust/                    # wrapper Rust (piloto mergeado, issue #2; TUI, issue #5)
│   ├── Cargo.toml           # definição do crate do wrapper
│   ├── PILOT.md             # escopo do piloto/TUI e resultados medidos
│   └── src/                 # módulos config, menu, cli e tui
└── docs/                    # arquitetura, status e armadilhas
```

## Como funciona

O wrapper apenas monta os argumentos do `yt-dlp` e executa o binário, herdando o terminal para que o progresso do download apareça ao vivo. Para vídeos, ele primeiro pede os metadados ao `yt-dlp` (`-J`) para listar as alturas disponíveis. O YouTube exige um PO Token para resoluções acima de 360p; o DownTube inicia o servidor Rust `bgutil-pot` localmente na porta 4416 e passa o plugin Python vendorizado ao `yt-dlp` com `--plugin-dirs`. O `yt-dlp` também usa o `deno` para resolver os desafios JavaScript do YouTube e o `ffmpeg` para muxar ou extrair o áudio. Veja [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) para detalhes.

## Solução de problemas

- **Downloads limitados a 360p**: o servidor de PO Token não está rodando ou o plugin não foi carregado. Confira se o `bgutil-pot` está ao lado do aplicativo e então execute `yt-dlp -v` em um link e procure `pot` na saída para ver qual provedor foi selecionado.
- **O Windows bloqueia o executável**: o binário não é assinado. Clique em **Mais informações** e depois em **Executar assim mesmo**.
- **Um download falha com HTTP 403**: atualize o aplicativo. Builds antigos apontavam o `--plugin-dirs` para a pasta errada e o PO Token nunca carregava.

## Contribuindo

Encontrou um bug ou tem uma ideia? Abra uma [issue](https://github.com/Leandro-74/DownTube/issues) ou envie um pull request. Problemas de resolução e de PO Token são a área mais sensível; inclua a saída detalhada do `yt-dlp` descrita em Solução de problemas.

## Licença

Este projeto está sob a licença MIT. Veja o arquivo [LICENSE](LICENSE) para detalhes.
