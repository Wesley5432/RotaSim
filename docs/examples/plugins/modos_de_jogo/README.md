# Modos de jogo: Ônibus, Motorista de App e Caminhoneiro

Um plugin Lua que acrescenta duas novas maneiras de jogar o RotaSim (e o openOMSI), e uma
economia aos três modos, sem mudar nada no jogo: ele funciona no Windows, no macOS, no Linux e no Android, e não precisa ser
compilado.

## Instalar

1. Copie a pasta `modos_de_jogo` para a pasta `plugins` do jogo (o botão **Pasta de plugins** na
   página **Plugins** do launcher abre ela).
2. Em **Configurações → Geral**, desligue **Desativar plugins**.
3. Abra um mapa com um veículo. No menu de pausa (**Esc**) aparece **Modos de jogo**; o atalho
   **Ctrl+Shift+J** abre o mesmo menu.

## Os modos

| Modo | Como se joga |
| --- | --- |
| **Ônibus** | as linhas e os horários do jogo, com economia: pegue uma linha e uma tabela no menu do jogo e ganhe **por km rodado em serviço** (como a remuneração por quilômetro das concessões), com a sua parte das **passagens vendidas**, R$ 1,50 por **parada no horário** (de 1 min adiantado a 3 min atrasado) e um bônus por **viagem concluída**, maior com boa direção e conforto. Parada pulada custa R$ 10, atropelamento R$ 1.500. Sem a economia, o plugin fica quieto no ônibus. |
| **Motorista de App** | fique online e aceite corridas. Busque o passageiro na coluna de luz verde (pare e abra a porta), leve-o até a coluna azul. Freadas, curvas fortes, excesso de velocidade, porta aberta andando e batidas tiram conforto, e o conforto vira a nota de 1 a 5 estrelas. Cinco estrelas às vezes rendem gorjeta. O preço tem bandeirada, valor por km e por minuto, taxa do aplicativo e dinâmico no horário de pico, de madrugada e com chuva. Há passageiros comuns, com pressa (pagam mais se você chegar antes da estimativa), com bagagem (embarque demorado), exigentes e idosos (sentem mais os trancos). |
| **Caminhoneiro** | escolha um dos fretes do quadro: carga, peso, origem, destino, prazo e pagamento. Pare na coluna laranja e puxe o freio de mão para carregar; descarregue na coluna roxa. Com carga, o veículo arranca e freia como um mais pesado. Carga **frágil** sofre com trancos, carga **perigosa** tem tolerância menor no radar e multa grave, carga **urgente** (refrigerada, encomendas) tem prazo curto e a fruta estraga depois do prazo. Batidas estragam qualquer carga; o pagamento cai com a carga danificada e com o atraso, e sobe 10 % na entrega adiantada. O tacógrafo segue a Lei 13.103: depois de 5h30 de direção é preciso parar 30 minutos, ou vem multa. A carreira tem **níveis** (veja abaixo). |

### A carreira de caminhoneiro

Cada entrega dá experiência (XP): pelos km, pelas toneladas, pela entrega no prazo e pela carga
inteira. Cada nível paga 4 % a mais por frete e deixa levar mais peso:

| Nível | XP | O que libera |
| --- | --- | --- |
| 1. Iniciante | 0 | cargas comuns, até 11 t |
| 2. Motorista | 300 | cargas **frágeis**, até 14 t |
| 3. Experiente | 900 | cargas **perigosas** (o curso MOPP), até 17 t |
| 4. Veterano | 2.000 | até 20 t |
| 5. Mestre da estrada | 4.000 | até 23 t |
| 6. Lenda do asfalto | 7.000 | até 26 t |

E mais:

- **Lucro estimado** no quadro: o pagamento menos o diesel e o desgaste da viagem, a ida até a
  coleta vazio e a entrega carregado. Um frete bem pago e longe pode render menos que um perto.
- **A carga gasta diesel**: carregado, o caminhão consome e desgasta mais, na proporção da carga
  para o peso dele.
- **Amarração**: curva forte faz a carga correr na carroceria e estraga um pouco qualquer carga
  (a frágil já sofre com qualquer tranco).
- **Limite de caminhão carregado**: com 10 t ou mais, o radar conta 80 km/h mesmo numa via mais
  rápida.

## A economia

Nos três modos, rodar custa (a configuração **Economia** desliga o diesel, o desgaste, a oficina
e o seguro, e o modo Ônibus inteiro; as multas do Caminhoneiro continuam):

| Despesa | Como é cobrada |
| --- | --- |
| **Diesel** | o que o tanque do veículo gasta, ao preço do litro (R$ 6,20); num veículo cujo tanque não baixa, uma estimativa pelo peso dele e pelos km |
| **Desgaste e pneus** | por km, maior num veículo mais pesado |
| **Oficina** | o conserto pedido no menu do jogo (pelos minutos que levou) e a lavagem (R$ 35) |
| **Seguro** | a franquia de uma batida grave, acima de 50 kJ (R$ 400) |
| **Multas** | radar, tacógrafo, frete abandonado, parada pulada, atropelamento |

O **extrato de hoje** (desta sessão de jogo) aparece no painel do modo e no menu de modos
(Ctrl+Shift+J), com cada entrada e saída, o resultado do dia, os últimos lançamentos e os
totais da carreira. O celular mostra o resultado do dia. A carteira pode ficar negativa: aí é
trabalhar para pagar as contas.

## O celular

Nos modos de app e de caminhão o navegador do jogo (**Shift+N**) vira um **celular** com o app do
modo (no Ônibus ele continua o navegador do jogo): hora, sinal e bateria em cima, o nome do app
com o resultado do dia e o **mapa com as ruas**. Por cima do
mapa ficam a seta para o lugar aonde ir, a distância, a velocidade e, embaixo, para quem é e o
nome do lugar:

- **Motorista de App**: o embarque do passageiro, depois o destino da corrida. Uma corrida
  oferecida pode ser aceita ou recusada direto no celular.
- **Caminhoneiro**: a coleta da carga, depois a entrega, com o prazo e o estado da carga.

Num jogo que já tem `omsi.map.navigate`, o navegador também **traça a rota pelas ruas** até lá,
com as curvas, e a distância é a do caminho. Num jogo mais antigo a seta e a distância são em
linha reta, marcadas *(reta)*. O celular precisa da tela inteira do navegador para plugins
(`omsi.ui.version` 6; os cartões por cima do mapa, 8). Ele pode ser desligado nas
configurações.

Os três modos dividem a mesma **carteira**, guardada entre as sessões, e cada um tem a sua
carreira (viagens e km em serviço; corridas e nota média; fretes, toneladas, nível e multas).

## Multiplayer

Numa sessão LAN ou num servidor, o plugin conversa com ele mesmo nos jogos dos outros
jogadores (quem não tem o plugin não vê nada e não é atrapalhado). Todos precisam ter o
plugin instalado para jogar junto.

- **Quem joga o quê**: o menu de modos mostra a tabela *Na sessão*, com o modo de cada jogador,
  as corridas e os fretes, e os ganhos, do maior para o menor.
- **Corridas disputadas**: quando aparece uma corrida para você, ela também vai para os outros
  motoristas de app que estão esperando a até 3 km do embarque. Quem aceitar primeiro leva:
  o jogo de quem recebeu o pedido decide, e os outros recebem o aviso "A corrida ficou com
  Fulano". Uma corrida vinda da rede diz *pedido da rede* no painel.
- **Comboio de caminhões**: com um frete aceito, **Convidar para comboio** manda o mesmo frete
  aos outros caminhoneiros da sessão, que o veem no quadro como *Comboio de Fulano*. Se vocês
  entregarem com até 3 minutos de diferença, cada um ganha **15 % a mais**.
- **Anúncios no chat** (desligado por padrão): cada corrida concluída e cada entrega vira uma
  linha no chat da sessão.

A carteira e a carreira continuam sendo de cada jogador, no próprio computador.

### Atalhos

| Tecla | O que faz |
| --- | --- |
| Ctrl+Shift+J | abre e fecha o menu de modos |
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
| Celular com GPS no navegador (Shift+N) | ligado |
| Colunas de luz nos pontos de embarque e entrega | ligado |
| App: segundos entre pedidos (média) | 45 |
| App: segundos para aceitar | 20 |
| App: tarifa base / por km / por minuto | R$ 4,00 / R$ 1,80 / R$ 0,35 |
| App: taxa do aplicativo | 25 % |
| Fretes: a carga pesa no veículo | ligado |
| Fretes: valor base / por km | R$ 120 / R$ 9 |
| Multa média / grave | R$ 130,16 / R$ 195,23 |
| Multiplayer: anunciar corridas e entregas no chat | desligado |
| Economia: diesel, desgaste, oficina e seguro custam | ligado |
| Economia: diesel (R$ por litro) | R$ 6,20 |
| Economia: desgaste e pneus | 100 % |
| Economia: franquia do seguro | R$ 400 |
| Ônibus: por km em serviço | R$ 3,50 |
| Ônibus: sua parte das passagens vendidas | 100 % |
| Ônibus: bônus por parada no horário / por viagem | R$ 1,50 / R$ 20 |

## Arquivos

| Arquivo | O que tem |
| --- | --- |
| `main.lua` | o menu de modos, as configurações, os atalhos e os eventos |
| `economia.lua` | a economia: os lançamentos, o diesel, o desgaste, a oficina, o seguro e o extrato |
| `onibus.lua` | o modo Ônibus: km em serviço, passagens, pontualidade |
| `uber.lua` | o modo Motorista de App |
| `caminhao.lua` | o modo Caminhoneiro |
| `celular.lua` | o celular no navegador: o app, o mapa, a seta e a rota até o lugar |
| `comum.lua` | os pontos do mapa, as colunas de luz, a direção, a carteira |
| `rede.lua` | o multiplayer: as mensagens entre os jogos, o status e o ranking |

Os dados ficam em `modos_de_jogo/data/storage.json`. Para começar a carreira do zero, apague
esse arquivo com o jogo fechado.
