# Modos de jogo: Motorista de App e Caminhoneiro

Um plugin Lua que acrescenta duas novas maneiras de jogar o RotaSim (e o openOMSI) sem mudar
nada no jogo: ele funciona no Windows, no macOS, no Linux e no Android, e não precisa ser
compilado.

## Instalar

1. Copie a pasta `modos_de_jogo` para a pasta `plugins` do jogo (o botão **Pasta de plugins** na
   página **Plugins** do launcher abre ela).
2. Em **Configurações → Geral**, desligue **Desativar plugins**.
3. Abra um mapa com um veículo. No menu de pausa (**Esc**) aparece **Modos de jogo**; o atalho
   **Ctrl+Shift+M** abre o mesmo menu.

## Os modos

| Modo | Como se joga |
| --- | --- |
| **Ônibus** | o jogo de sempre: o plugin fica quieto |
| **Motorista de App** | fique online e aceite corridas. Busque o passageiro na coluna de luz verde (pare e abra a porta), leve-o até a coluna azul. Freadas, curvas fortes, excesso de velocidade, porta aberta andando e batidas tiram conforto, e o conforto vira a nota de 1 a 5 estrelas. Cinco estrelas às vezes rendem gorjeta. O preço tem bandeirada, valor por km e por minuto, taxa do aplicativo e dinâmico no horário de pico, de madrugada e com chuva. Há passageiros comuns, com pressa (pagam mais se você chegar antes da estimativa), com bagagem (embarque demorado), exigentes e idosos (sentem mais os trancos). |
| **Caminhoneiro** | escolha um dos fretes do quadro: carga, peso, origem, destino, prazo e pagamento. Pare na coluna laranja e puxe o freio de mão para carregar; descarregue na coluna roxa. Com carga, o veículo arranca e freia como um mais pesado. Carga **frágil** sofre com trancos, carga **perigosa** tem tolerância menor no radar e multa grave, carga **urgente** (refrigerada, encomendas) tem prazo curto e a fruta estraga depois do prazo. Batidas estragam qualquer carga; o pagamento cai com a carga danificada e com o atraso, e sobe 10 % na entrega adiantada. O tacógrafo segue a Lei 13.103: depois de 5h30 de direção é preciso parar 30 minutos, ou vem multa. |

Os dois modos dividem a mesma **carteira**, guardada entre as sessões, e cada um tem a sua
carreira (corridas, nota média, fretes, toneladas, multas).

### Atalhos

| Tecla | O que faz |
| --- | --- |
| Ctrl+Shift+M | abre e fecha o menu de modos |
| Ctrl+Shift+A | fica online / aceita a corrida; no Caminhoneiro, aceita o primeiro frete do quadro |
| Ctrl+Shift+X | recusa ou cancela a corrida; abandona o frete |
| F10 | dá o mouse aos painéis (os botões também respondem a um clique sem ele) |

### De onde vêm os pontos

Os pontos de embarque e de carga são as **paradas** e os **pontos de início** do mapa. O jogo só
conhece as paradas dos tiles carregados, perto da câmera, então o plugin guarda cada parada por
onde você passa (por mapa): quanto mais você dirige, mais longe as corridas e os fretes podem ir.
Num mapa novo, dirija um pouco antes de ficar online.

## Configurações

Em **Plugins → Modos de jogo → Configurações** (ou no botão do menu de modos):

| Configuração | Padrão |
| --- | --- |
| Colunas de luz nos pontos de embarque e entrega | ligado |
| App: segundos entre pedidos (média) | 45 |
| App: segundos para aceitar | 20 |
| App: tarifa base / por km / por minuto | R$ 4,00 / R$ 1,80 / R$ 0,35 |
| App: taxa do aplicativo | 25 % |
| Fretes: a carga pesa no veículo | ligado |
| Fretes: valor base / por km | R$ 120 / R$ 9 |
| Multa média / grave | R$ 130,16 / R$ 195,23 |

## Arquivos

| Arquivo | O que tem |
| --- | --- |
| `main.lua` | o menu de modos, as configurações, os atalhos e os eventos |
| `uber.lua` | o modo Motorista de App |
| `caminhao.lua` | o modo Caminhoneiro |
| `comum.lua` | os pontos do mapa, as colunas de luz, a direção, a carteira |

Os dados ficam em `modos_de_jogo/data/storage.json`. Para começar a carreira do zero, apague
esse arquivo com o jogo fechado.
