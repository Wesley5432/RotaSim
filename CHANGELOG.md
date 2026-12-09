# Changelog

Releases are started by hand from main as the beta MAJOR.MINOR.PATCH, and tested betas are
promoted to stable releases (see [docs/VERSIONING.md](docs/VERSIONING.md)); the downloads are on the
[Releases](https://github.com/Wesley5432/RotaSim/releases) page.

## Unreleased

### New and improved

- **PCD passageiros e elevador**: suporte a passageiros cadeirantes e elevador no ônibus (RotaSim).
- **Compatibilidade Mali/GPUs fracas**: ajustes de render para GPUs móveis/low-end, mantendo gráficos quando possível.
- **Colisão mais realista**: melhorias em colisão de veículos/objetos.
- **Diagnósticos de desempenho**: logs de frame time e tiles de sombra de lâmpada para investigação.

## RotaSim (independente do openOMSI)

- **Nome e pasta próprios** - o RotaSim guarda configurações, logs e sessões em
  ~/.rotasim (Windows: C:\Users\<você>\.rotasim). Na primeira vez que abre, ele **copia**
  as configurações, controles, servidores e favoritos de uma instalação do openOMSI
  (~/.rotasim), sem apagar nada: os dois podem ficar instalados lado a lado.
- **Instala ao lado do openOMSI** - no Windows em %LOCALAPPDATA%\Programs\RotaSim, com
  entrada própria em *Aplicativos instalados*; no Android como um app próprio
  (org.rotasim.game), usando a mesma pasta openOMSI do armazenamento (a cópia do OMSI 2
  e os mods não precisam ser copiados duas vezes).
- **Atualizações deste repositório** - o launcher procura versões novas nas
  [Releases do RotaSim](https://github.com/Wesley5432/RotaSim/releases), não nas do openOMSI.
- **Multiplayer compatível** - o protocolo de rede é o mesmo do openOMSI (versão 18):
  jogadores de RotaSim e de openOMSI da mesma geração podem dirigir juntos.
- **Mais leve em PC antigo e vídeo integrado** - primeira execução usa Low em vídeo integrado/PC fraco, sem RT em vídeo compartilhado, menos VRAM em pouca RAM.
