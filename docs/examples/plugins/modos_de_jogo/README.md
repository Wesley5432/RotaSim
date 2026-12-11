# Modos de jogo: Motorista de App e Caminhoneiro

Um plugin Lua que acrescenta duas novas maneiras de jogar o RotaSim (e o openOMSI) sem mudar
nada no jogo: ele funciona no Windows, no macOS, no Linux e no Android, e não precisa ser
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
| **Ônibus** | o jogo de sempre: o plugin fica quieto |
| **Motorista de App** | fique online e aceite corridas. Busque o passageiro na coluna de luz verde (pare e abra a porta), leve-o até a coluna azul. Freadas, curvas fortes, excesso de velocidade, porta aberta andando e batidas tiram conforto, e o conforto vira a nota de 1 a 5 estrelas. Cinco estrelas às vezes rendem gorjeta. O preço tem bandeirada, valor por km e por minuto, taxa do aplicativo e dinâmico no horário de pico, de madrugada e com chuva. Há passageiros comuns, com pressa (pagam mais se você chegar antes da estimativa), com bagagem (embarque demorado), exigentes e idosos (sentem mais os trancos). |
| **Caminhoneiro** | escolha um dos fretes do quadro: carga, peso, origem, destino, prazo e pagamento. Pare na coluna laranja e puxe o freio de mão para carregar; descarregue na coluna roxa. Com carga, o veículo arranca e freia como um mais pesado. Carga **frágil** sofre com trancos, carga **perigosa** tem tolerância menor no radar e multa grave, carga **urgente** (refrigerada, encomendas) tem prazo curto e a fruta estraga depois do prazo. Batidas estragam qualquer carga; o pagamento cai com a carga danificada e com o atraso, e sobe 10 % na entrega adiantada. O tacógrafo segue a Lei 13.103: depois de 5h30 de direção é preciso parar 30 minutos, ou vem multa. |

## O celular

Nos dois modos o navegador do jogo (**Shift+N**) vira um **celular** com o app do modo: hora,
sinal e bateria em cima, o nome do app com os ganhos do dia e o **mapa com as ruas**. Por cima do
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

Os dois modos agora fazem parte de uma **carreira de transporte integrada**: a mesma carteira,
experiência, reputação e extrato financeiro são usados pelo Motorista de App e pelo Caminhoneiro.
Concluir corridas e fretes concede XP; a avaliação do passageiro, o prazo e a integridade da carga
influenciam a reputação. A tela **Carreira / Economia**, no seletor de modos, mostra nível,
progresso, saldo, receitas, despesas, resultado acumulado, estatísticas das duas profissões e os
oito últimos movimentos. Multas, receitas e custos operacionais também entram no extrato. Cada corrida desconta
combustível/manutenção estimados por km (R$ 0,65/km por padrão); cada frete desconta R$ 2,20/km.
Os dois valores podem ser ajustados em **Plugins → Modos de jogo → Configurações**. O painel
mostra o resultado líquido, não apenas o faturamento bruto. O histórico mantém os 40 movimentos
mais recentes, sem apagar os totais acumulados. O saldo antigo é preservado; os totais de
receitas, despesas, experiência e reputação começam a ser contabilizados a partir desta versão.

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
| Economia: custo operacional estimado do App | R$ 0,65/km |
| Economia: custo operacional estimado do caminhão | R$ 2,20/km |
| Fretes: a carga pesa no veículo | ligado |
| Fretes: valor base / por km | R$ 120 / R$ 9 |
| Multa média / grave | R$ 130,16 / R$ 195,23 |
| Multiplayer: anunciar corridas e entregas no chat | desligado |

## Arquivos

| Arquivo | O que tem |
| --- | --- |
| `main.lua` | o menu de modos, as configurações, os atalhos e os eventos |
| `uber.lua` | o modo Motorista de App |
| `caminhao.lua` | o modo Caminhoneiro |
| `celular.lua` | o celular no navegador: o app, o mapa, a seta e a rota até o lugar |
| `comum.lua` | pontos do mapa, direção, carteira compartilhada, extrato, experiência e reputação |
| `rede.lua` | o multiplayer: as mensagens entre os jogos, o status e o ranking |

Os dados ficam em `modos_de_jogo/data/storage.json`. Para começar a carreira do zero, apague
esse arquivo com o jogo fechado.
