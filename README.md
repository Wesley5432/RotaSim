<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logos/openomsi-wordmark-light.svg">
    <img alt="RotaSim" src="assets/logos/openomsi-wordmark-dark.svg" width="420">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/Wesley5432/RotaSim/releases/latest"><img alt="Versão" src="https://img.shields.io/github/v/release/Wesley5432/RotaSim?label=vers%C3%A3o&color=f47f30&style=for-the-badge"></a>
  <a href="LICENSE"><img alt="Licença" src="https://img.shields.io/badge/licen%C3%A7a-AGPL--3.0--only-2d3138?style=for-the-badge"></a>
</p>

> [!NOTE]
> **O RotaSim é um fork independente do [openOMSI](https://github.com/openOMSI-org/openOMSI).**
> Não é uma versão oficial do openOMSI e não é mantido nem endossado pela organização
> openOMSI.org. Problemas do RotaSim devem ser relatados nas
> [Issues deste repositório](https://github.com/Wesley5432/RotaSim/issues), não no openOMSI.

**RotaSim** é um simulador de ônibus que carrega os mapas, ônibus, cenários e mods do
**OMSI 2** como eles são, escrito em Rust: 64 bits, multithread, com renderização moderna
(Vulkan / DirectX 12 / Metal / OpenGL via wgpu). Ele parte do openOMSI (versão 0.3.59 beta
e as correções que vieram depois dela) e tem como foco:

* **desempenho gráfico** - tempo de quadro menor, ray tracing e DLSS/FSR mais estáveis;
* **PCs antigos e vídeo integrado** - começar e continuar rodando sem travar em placas
  fracas (Intel HD/UHD/Iris, AMD Vega integrada, GPUs antigas), caindo sozinho para um modo
  mais leve quando o driver não aguenta;
* **compatibilidade com mods e mapas do OMSI 2**;
* **Android**.

> [!IMPORTANT]
> **O RotaSim precisa de uma cópia instalada do OMSI 2.** Ele não traz conteúdo de jogo
> próprio: roda nos mapas, veículos e arquivos do seu OMSI 2 e **não inicia sem eles**.

## O que muda em relação ao openOMSI

* **Nome e pasta próprios** - o RotaSim guarda configurações, logs e sessões em
  `~/.rotasim` (Windows: `C:\Users\<você>\.rotasim`). Na primeira vez que abre, ele **copia**
  as configurações, controles, servidores e favoritos de uma instalação do openOMSI
  (`~/.openomsi`), sem apagar nada: os dois podem ficar instalados lado a lado.
* **Instala ao lado do openOMSI** - no Windows em `%LOCALAPPDATA%\Programs\RotaSim`, com
  entrada própria em *Aplicativos instalados*; no Android como um app próprio
  (`org.rotasim.game`), usando a mesma pasta `openOMSI` do armazenamento (a cópia do OMSI 2
  e os mods não precisam ser copiados duas vezes).
* **Atualizações deste repositório** - o launcher procura versões novas nas
  [Releases do RotaSim](https://github.com/Wesley5432/RotaSim/releases), não nas do openOMSI.
* **Multiplayer compatível** - o protocolo de rede é o mesmo do openOMSI (versão 18):
  jogadores de RotaSim e de openOMSI da mesma geração podem dirigir juntos.

* **Mais leve em PC antigo e vídeo integrado** - na primeira vez o RotaSim escolhe a
  predefinição *Low* para vídeo integrado (Intel HD/UHD/Iris/Xe, AMD Vega e "Radeon Graphics")
  e para computadores com menos de 8 GB de RAM; desliga o ray tracing em chips de vídeo
  compartilhado ou pequenos; usa menos memória de textura em máquinas com pouca RAM; e, se as
  mesmas configurações gráficas fizerem o driver reiniciar a placa em duas viagens, passa a
  usar gráficos mais leves até você mudar alguma delas (`OMSI_FULL_GPU=1` desativa tudo isso).
* **Passageiros cadeirantes (PCD)** - uma parte dos adultos que esperam nos pontos vem de
  cadeira de rodas (*Configurações → Jogabilidade → Passageiros → Passageiros cadeirantes*,
  3 % por padrão). Eles esperam sentados na cadeira, ocupam só o espaço em pé junto a uma porta
  de entrada (nunca um assento), entram pela porta mais próxima desse espaço, viajam de graça e
  só entram ou saem depois que a porta fica aberta com o ônibus parado o tempo da rampa
  (8 segundos). Sem espaço livre, esperam o próximo ônibus. O motorista recebe um aviso quando
  um cadeirante está na porta, quando vai descer e quando ficou no ponto por falta de espaço.
* **Elevador PCD no ônibus** - o ônibus que você dirige tem um elevador na porta do lado da
  calçada mais perto do meio. **Alt+L** (ou o botão de cadeira de rodas no painel de toque do
  celular) abre e desce o elevador até a calçada, depois sobe até o piso e recolhe, com
  animação e o ônibus parado com a porta aberta. Os cadeirantes esperam na calçada, sobem e
  descem pelo elevador. Mods podem animar o próprio elevador pelas variáveis
  `RotaSim_Lift_Out`, `RotaSim_Lift_Low` e `RotaSim_Lift_Goal` (*Configurações → Jogabilidade →
  Passageiros → Elevador PCD*).

Todas as mudanças estão no [CHANGELOG](CHANGELOG.md), na seção *RotaSim*.

## O que vem do openOMSI

* **Seu conteúdo do OMSI 2, sem mudanças** - mapas, ônibus, tráfego, cenários, scripts,
  tabelas de horário, arquivos HOF, clima e plugins carregam como no OMSI 2.2.032. A pasta do
  OMSI 2 nunca é alterada.
* **Um motor novo** - 64 bits (sem o limite de 2 GB), tiles e texturas carregados em threads
  separadas, quatro modos gráficos, de *Vanilla* (parecido com o OMSI 2) a *Enhanced+*
  (iluminação PBR com sombras e reflexos por ray tracing), DLSS, FSR e geração de quadros.
* **Um launcher** - mapa, linha, tour, ônibus e pintura numa tela só, com mapa da rota e
  prévia do ônibus; mods de uma pasta ou de um `.zip`/`.7z`/`.rar`; teclado, volantes, pedais
  e force feedback.
* **Bondes, metrôs, trens e trólebus**, **multiplayer** (LAN e servidor dedicado), **VR**
  (OpenXR no Windows) e **plugins** em Lua ou `.oop`.

## Download

As versões ficam em [**Releases**](https://github.com/Wesley5432/RotaSim/releases). Os
arquivos ainda usam o nome técnico do projeto de origem:

| Plataforma | Arquivo |
| --- | --- |
| Windows x64 / ARM64 | `openOMSI-<versão>-windows-x64-setup.exe` - instala o RotaSim na sua pasta de usuário, sem direitos de administrador (ou o `.zip`: execute `openomsi.exe`) |
| macOS 11+ | `openOMSI-<versão>-macos-arm64.dmg` / `-macos-x64.dmg` |
| Linux x64 / ARM64 | `openOMSI-<versão>-linux-x64.zip` - execute `openomsi` |
| Android 8.0+ (arm64) | `openOMSI-<versão>-android-arm64.apk` - veja [docs/ANDROID.md](docs/ANDROID.md) |
| Servidor dedicado | `openOMSI-<versão>-server-<linux\|windows>-<x64\|arm64>.zip` |

## Instalação

1. **Instale** o OMSI 2 (Steam ou mídia) com o conteúdo original.
2. **Instale o RotaSim.** No Windows o `-setup.exe` instala em
   `%LOCALAPPDATA%\Programs\RotaSim`. O `.zip` vai para uma pasta onde você pode gravar
   (Documentos, uma pasta de jogos ou a própria pasta do OMSI 2), não `Arquivos de Programas`.
3. **Abra.** O launcher normalmente encontra o OMSI 2 sozinho (bibliotecas do Steam e pastas
   comuns). Se não encontrar, abra **Setup**, clique em **Browse…** ao lado de *OMSI 2 folder*
   e escolha a pasta com `Omsi.exe`, `maps` e `Vehicles`.
4. **Dirija:** escolha mapa, linha, tour e ônibus na página **Drive** e clique em
   **Start the duty**.

### PC antigo ou vídeo integrado

* Atualize o driver de vídeo pelo site da Intel, AMD ou NVIDIA (não o que o Windows instala).
* Em **Settings → Graphics** escolha a predefinição *Low* (modo *Vanilla*, 75 % de resolução,
  sem sombras do sol).
* Se o jogo fechar ou disser que "o dispositivo gráfico foi perdido", o RotaSim tenta de novo
  sozinho com uma API gráfica mais simples; em **Settings → Graphics → Graphics API** dá para
  escolher DirectX 12, OpenGL ou ANGLE (DirectX 11) à mão.
* Os logs ficam em `~/.rotasim` (`game.log` é o da última partida). **Settings → General →
  Support → Support package** salva um pacote de suporte para anexar a uma issue.

## Documentação

A documentação do motor fica em [`docs/`](docs) (escrita pelo projeto openOMSI; onde ela diz
"openOMSI", vale o mesmo para o RotaSim, e a pasta de dados é `~/.rotasim`):
[Primeiros passos](docs/GETTING_STARTED.md) ·
[Gráficos](docs/GRAPHICS.md) ·
[Mods](docs/MODS.md) ·
[Problemas](docs/TROUBLESHOOTING.md) ·
[Multiplayer](docs/MULTIPLAYER.md) ·
[Android](docs/ANDROID.md) ·
[Compilação](docs/BUILDING.md) ·
[Formatos](docs/FORMATS.md) ·
[Variáveis de depuração](docs/DEBUG_FLAGS.md).

## Compilar

```sh
git clone https://github.com/Wesley5432/RotaSim.git RotaSim && cd RotaSim
scripts/build-linux.sh        # Linux   → dist/linux/openomsi
scripts\build-windows.cmd     # Windows → dist\windows\openomsi.exe
scripts/build-macos.sh        # macOS   → dist/macos/openOMSI.app
scripts/build-android.sh      # Android → dist/android/openOMSI-<versão>.apk (app RotaSim)
scripts/build-server.sh       # servidor → dist/server
```

Precisa do [Rust estável](https://rustup.rs) mais recente e do compilador C da plataforma (no
Linux também os cabeçalhos do WebKitGTK 4.1); detalhes em [docs/BUILDING.md](docs/BUILDING.md).

## Licença e créditos

O RotaSim é distribuído sob a [GNU Affero General Public License, versão 3 apenas](LICENSE)
(`AGPL-3.0-only`), a mesma licença do openOMSI: quem distribuir o RotaSim, ou oferecê-lo
como serviço em rede, precisa oferecer o código-fonte correspondente sob a mesma licença.
O aviso histórico MIT do código original continua em `LICENSE`. Arquivos de terceiros mantêm
as próprias licenças; veja [NOTICE.md](NOTICE.md).

O RotaSim é baseado no trabalho do projeto [openOMSI](https://github.com/openOMSI-org/openOMSI):
o código original foi criado por `usonskyyyy` e é mantido pela organização
[openOMSI.org (`openOMSI-org`)](https://github.com/openOMSI-org) e seus
[colaboradores](CONTRIBUTORS.md). O nome e os logotipos do openOMSI pertencem a eles (veja
[TRADEMARKS.md](TRADEMARKS.md)); o RotaSim usa nome e logotipo próprios e cita o openOMSI
apenas para atribuição e compatibilidade. Algumas ideias do openOMSI vêm do trabalho público
do [neoOMSI](https://github.com/neoOMSI/neoOMSI).

OMSI e OMSI 2 são marcas de seus respectivos donos. O RotaSim é um projeto independente e não
tem relação com eles.
