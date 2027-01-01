<!-- =============================================================================
EH3D-PHOENIX-CAD
Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
GPL-3.0-or-later - see LICENSE
============================================================================= -->

<p align="center">
  <img src="images/EH3D_PHOENIX_CAD_BANNER.svg" alt="EH3D-PHOENIX-CAD banner" width="100%">
</p>

# <img src="images/brand/icon-64.png" alt="" width="40" height="40" align="absmiddle"> EH3D-PHOENIX-CAD
<p align="center"><a href="README.md">🇺🇸 English</a> | <a href="README_spa.md">🇪🇸 Español</a> | <a href="README_fra.md">🇫🇷 Français</a> | <a href="README_ita.md">🇮🇹 Italiano</a> | <a href="README_deu.md">🇩🇪 Deutsch</a> | <a href="README_zho.md">🇨🇳 中文</a> | <a href="README_jpn.md">🇯🇵 日本語</a> | 🇵🇹 <b>Português</b></p>

### EH3D-PHOENIX-CAD: planeado como um CAD mecânico paramétrico centrado no projeto de caixas, chassis e dissipadores térmicos. Existe um primeiro modelo de caixas como biblioteca com uma janela que nunca foi aberta num ecrã; nada foi executado numa máquina.

<p align="center">
  <img src="https://img.shields.io/badge/License-GPL%203.0--or--later-blue.svg" alt="GPL 3.0 or later">
  <img src="https://img.shields.io/badge/Stack-Rust%20%2B%20Markdown%20%2B%20Python-blue.svg" alt="Rust, Markdown and Python">
  <img src="https://img.shields.io/badge/Languages-8-00E5FF.svg" alt="Languages">
  <img src="https://img.shields.io/badge/Tests-2346-2EA043.svg" alt="Tests">
  <img src="https://img.shields.io/badge/Version-0.2.7-0f6cbd.svg" alt="Version">
  <img src="https://img.shields.io/badge/Maturity-scaffolding-FFB020.svg" alt="Maturity">
</p>

---

**Verificação de honestidade - o que funciona hoje:** uma biblioteca Rust com uma caixa paramétrica: comprimentos em nanómetros inteiros com o seu próprio intervalo, furos nas faces (redondos, escareados, com rebaixo para a cabeça, retangulares e ovais), arestas arredondadas e chanfradas, parâmetros escritos como fórmulas com unidades sobre variáveis, constantes e outros parâmetros (frações exatas, excesso verificado), operações de alteração estruturadas que comunicam os conflitos e deixam o modelo intacto, postes sob os furos de fixação de uma placa com uma tampa aparafusada neles, a receita da caixa guardada no domínio mecânico do ficheiro de projeto, um script ao estilo OpenSCAD e uma verificação de encaixe contra o envelope de uma placa. Uma janela (egui, com `--features gui`) mostra a árvore do modelo, as propriedades de cada elemento, uma vista 3D e uma planta (onde se arrastam furos e postes com o rato e se medem distâncias e ângulos; o script, o ficheiro STEP e o relatório de ajuste são escritos num ficheiro a partir de um menu, nunca sobre um ficheiro que existe, a menos que a caixa para isso esteja assinalada; um menu Relatórios mostra o plano de corte, a tabela de furos, a folga entre peças, as posições, a massa e o centro de massa e o desenho de um esboço como texto nas oito línguas), e um comando `check` lê um projeto e imprime as suas medidas, o encaixe e o estado de cada passo; a lógica da janela é testada sem ecrã. Tem 2346 testes próprios e passam num computador. Só foi experimentada com modelos feitos pelos seus próprios testes; a janela nunca foi aberta num ecrã e nada foi executado numa máquina, e o ficheiro STEP que escreve só foi relido por este programa, e o esboço 2D (geometria, restrições, um solucionador e uma janela para o desenhar e cotar), que é guardado no ficheiro de projeto e cujos contornos fechados podem ser extrudidos a partir de uma face ou escavados nela como passos da receita, só foi experimentado com esboços feitos pelos seus próprios testes e a sua janela ainda não foi aberta num ecrã, enquanto os padrões de furos e postes e as alhetas de arrefecimento (com uma estimativa simples do calor que cedem ao ar parado, comparada com nenhuma medição) existem mas só foram experimentados com modelos feitos pelos seus próprios testes, e o mesmo vale para as peças de um catálogo (perfis cortados a um comprimento, parafusos e esquadros lidos de ficheiros de biblioteca e colocados no modelo, com lista de materiais, lista de corte e o volume e a massa conforme a densidade de cada material; a biblioteca dos exemplos é inventada), e o mesmo vale para as montagens simples dessas peças (uma peça colocada contra outra ao longo de um eixo com um afastamento, um alinhamento ou um empilhamento, e uma verificação de que peças partilham volume com as formas exatas de perfis, esquadros e parafusos, com um parafuso permitido através do furo de um esquadro; as duas montagens de exemplo são inventadas). O sólido do modelo pode ser escrito como ficheiro STL (binário ou de texto, com a superfície fechada verificada contra o volume exato; algumas formas são recusadas) e a planta, o alçado e o perfil como desenhos DXF e SVG, a partir do menu Exportar ou com o comando `export`; nenhum destes ficheiros foi aberto num programa de corte, de CAD ou de desenho. Os ficheiros STEP de sólidos feitos de faces planas, cilindros, cones e esferas podem ser lidos (o perfil de um esboço elevado a prisma é escrito como tal), a massa e a inércia do que é lido são calculadas a partir dos seus triângulos, e um desenho DXF da caixa pode levar a folha de um formato de papel a uma escala normalizada; nenhum programa de CAD abriu estes ficheiros. Na linha de comandos pode verificar-se uma malha para impressão (cascas, género, arestas abertas, superfícies do avesso, raios de giração), soldá-la e virá-la para o lado certo; podem converter-se valores e ângulos (polegadas em frações, graus-minutos-segundos), listar círculos de furos, repartir o custo de uma lista com um imposto, medir pontos, comparar a configuração com os valores por defeito, resumir esboços e começar projetos novos a partir de modelos; nada disto foi experimentado numa máquina. Podem ler-se e escrever-se ficheiros de outros programas (pacotes 3MF comprimidos, STL tolerante, PLY, OFF, faces DXF, STEP facetado e desenhos SVG), converter, escalar, rodar, espelhar e repetir sólidos em padrões, cortá-los com um plano ou uma caixa e seccioná-los, e calcular limites e ajustes ISO 286 a partir de uma tabela comparada com tabelas publicadas por fabricantes (não com o texto da norma); nada disto foi experimentado com ficheiros de outros programas nem numa máquina. O histórico de um desenho é um grafo de dependências (parâmetros com fórmulas e unidades, operações sobre caixas alinhadas com os eixos com booleanas exatas, uma reconstrução que só faz o que uma edição toca, um erro com código para cada nó e o comando `history-check`), o motor numérico do solver de esboços é um crate próprio, e a janela está organizada com o quadro de painéis da suite (painéis que se podem retirar, repor, mover, flutuar e recolher, espaços de trabalho e uma barra de menus); só foi experimentado com históricos feitos pelos próprios testes e a janela nunca foi aberta num ecrã. As folhas de desenho 2D (vistas dos sólidos do histórico com arestas visíveis e ocultas, cotas ligadas por identificadores aos nós do histórico e aos esboços que seguem uma edição e apontam as órfãs, camadas, balões ligados à lista de materiais derivada do histórico com números de item que não mudam, cortes com tracejado e pormenores, tolerâncias ISO 286, cotas em cadeia e ordenadas, uma tabela de revisões, uma legenda, vistas interrompidas, notas com linha de chamada, atributos livres das peças, ficheiros SVG, PDF e DXF, os comandos `drawing-check` e `drawing-export` e um painel da janela) só foram experimentadas com sólidos e esboços feitos pelos próprios testes, e nenhum ficheiro foi aberto num programa de desenho. Um projeto pode ainda viver no ramo `cad` de um único ficheiro `.eh3d` da suíte, onde cada programa guarda o seu próprio ramo: este programa faz uma caixa à volta da placa que o ramo `pcb` descreve, avisa quando a placa mudou, move as colunas com os seus furos, verifica que as implantações dos componentes têm espaço, abre as aberturas dos conectores e devolve o STL, as faces planificadas e as colunas; completam-no os seletores sobre os nomes estáveis e uma tabela dos parâmetros face aos limites. O programa de placas escreve essa descrição, mas aqui ainda não foi lida nenhuma escrita por ele: só foi experimentado com placas inventadas pelos testes. O menu Ficheiro da janela abre, guarda e lista os ramos de um ficheiro destes, conserva o original de uma importação e importa a placa para a caixa, e o comando `sketch-check` assinala o que está errado ou quase certo num ficheiro de esboço; nada disto foi visto num ecrã nem experimentado num projeto real. Um projeto pode guardar variantes (valores com nome das suas variáveis) que se aplicam, se verificam e se exportam num ficheiro cada uma, uma cota de um esboço pode ser de referência (lê-se e não fixa nada), e a janela edita o título e a descrição de um projeto `.eh3d` e verifica as assinaturas dos seus ramos com chaves públicas de confiança; isto só foi experimentado pelos testes e as janelas novas nunca foram vistas num ecrã. Uma variante também pode desativar e ativar passos, uma variável pode seguir uma cota de referência de um esboço e as variantes são escritas e lidas como uma tabela, com os seus valores; isto também só foi experimentado pelos testes. O ficheiro STEP contém o modelo inteiro: as extrusões, as bolsas e as alhetas como parte da caixa, e as peças colocadas e os corpos de revolução e de varrimento com as suas faces exatas (o que não se pode escrever assim, como um círculo de revolução que toca no eixo, como sólidos de faces planas; uma esfera varrida por parte de uma volta é lida de novo, e as cores dos ficheiros STL binários e DXF são mostradas); nenhum programa de CAD o abriu. Também troca ficheiros com outros programas: um desenho DXF com elipses, splines e blocos é lido como esboço, os sólidos são lidos e escritos em glTF binário, os ficheiros de placa IDF 3.0 são lidos como placa e voltam a ser escritos, e `mesh-draft-check` diz se um sólido sai de um molde de duas metades. Tudo isto só foi experimentado pelos testes, com ficheiros feitos pelo próprio programa ou escritos à mão. A janela do esboço tem ferramentas de elipse, spline e linha tangente, e uma extrusão ou uma caixa pode usar apenas alguns contornos de um esboço; nada disto foi visto num ecrã.

---

> **Estado de segurança (safety) e de segurança informática:** este repositório está nos primeiros passos e não é um sistema de segurança (safety). Nada do que está escrito aqui substitui os limites, os bloqueios e a paragem de emergência da máquina e do seu controlador.

## 📋 Num relance

| | |
|---|---|
| Versão | `0.2.7` |
| Maturidade | Estrutura inicial |
| Testes | 2346 |
| Tecnologias | Rust, Markdown, Python 3.10+ |
| Em hardware real | Ainda não executado em hardware |

**Ir para:** [Visão geral](#-visão-geral) · [Arquitetura](#-arquitetura) · [Início rápido](#-início-rápido) · [Testes](#-testes) · [Estrutura do repositório](#-estrutura-do-repositório) · [Projetos relacionados](#-projetos-relacionados)

## 🚦 Estado do projeto

Cada linha é uma parte deste repositório e a luz diz até onde chega hoje. É escrita com o que o repositório consegue demonstrar (testes, compilações, execuções), não com o que está previsto.

🟢 Feito e verificado · 🟡 Funciona, com limites conhecidos · 🟠 Feito a meio ou ainda por verificar · 🔴 Por fazer ou a não funcionar

| Área | Estado | O que significa aqui |
|---|---|---|
| Verificações do repositório | 🟡 | A verificação do repositório, a das imagens e os 4 testes da base correm na CI e passam. |
| Testes | 🟡 | Os 2346 testes da biblioteca Rust e os 4 da base passam num computador. Usam apenas modelos feitos pelos próprios testes. |
| Hardware real | 🟠 | Não foi executado em nenhuma máquina nem placa: nada aqui foi experimentado em hardware. |
| Função planeada | 🟠 | Feita em parte: existem uma caixa paramétrica com furos, postes e uma tampa aparafusada, um script ao estilo OpenSCAD, uma verificação de encaixe e a receita da caixa no ficheiro de projeto, e um primeiro escritor de STEP cujos ficheiros só este programa leu; existe um esboço 2D com restrições, um solucionador e uma janela para o desenhar, guardado no ficheiro de projeto e que pode ser extrudido a partir de uma face ou escavado nela, mas a sua janela ainda não foi aberta num ecrã; existem padrões de furos e postes e alhetas de arrefecimento com uma estimativa do seu calor, experimentados só com modelos feitos pelos testes; existem as peças de um catálogo (perfis, parafusos e esquadros de ficheiros de biblioteca) colocadas no modelo com lista de materiais e a massa de cada material, experimentadas só com peças inventadas; existem montagens simples dessas peças (uma peça colocada contra outra ao longo de um eixo e uma verificação de que peças partilham volume), experimentadas só com peças inventadas. Existem folhas de desenho 2D com vistas, cotas que seguem o modelo, camadas e balões ligados à lista, experimentadas só com sólidos feitos pelos testes. |
| Requisitos | 🟠 | 45 requisitos estão em protótipo (FCAD-001 a FCAD-045, ver docs/REQUIREMENTS.md) e nenhum está validado. |

## 🎯 Visão geral

* **Planeado:** O EH3D-PHOENIX-CAD pretende ser um CAD mecânico paramétrico centrado no projeto de caixas, chassis e dissipadores, como biblioteca com janela, com interface de linha de comandos e, quando se aplicar, um tipo de tarefa do servidor. A biblioteca existe com uma primeira caixa paramétrica, uma janela que mostra a árvore, as propriedades, uma vista 3D e uma planta, onde se arrastam furos e postes com o rato e se medem distâncias e ângulos (nunca aberta num ecrã) e um comando `check`; a tarefa do servidor ainda não existe, as alhetas de arrefecimento (com uma estimativa do seu calor) não estão no ficheiro STEP, e o ficheiro STEP só foi relido por este programa.
* **Anexos do projeto:** a janela tem o painel «Anexos» da suite (Ver, ou *Ficheiro > Projeto da suite*): as folhas de dados, manuais e outros ficheiros do projeto `.eh3d` são listados, anexados (um ficheiro ou apenas uma ligação), ligados a um componente, extraídos e retirados depois de uma pergunta, e mostrados ao lado da lista; programas, scripts e tipos desconhecidos perguntam antes de saírem do projeto, nada é transferido e os pacotes trazem a biblioteca de PDF (PDFium) com as suas licenças. Só foi experimentado por testes, nunca num ecrã.
* **Ficheiros de outros programas vistos no interior:** um anexo 3D ou DXF plano do projeto, o original guardado por uma importação ou um ficheiro do disco (*Ficheiro > Ver um ficheiro 3D ou DXF*, `--viewer FICHEIRO`) é mostrado como sólido sombreado ou como linhas, com o tamanho, o volume quando é fechado, se cabe dentro da caixa, vistas retas e a distância entre dois vértices. Nada é escrito; os limites são a secção `[model_view]`. A superfície pode ser suavizada entre as suas arestas vivas e, cortada para ver o interior, fechada por uma face tracejada da qual se indica a área. O corte pode inclinar-se em relação ao seu eixo, e a secção é medida (largura, altura, contorno, área e distâncias sobre ela).
* **Assinar o projeto da suite:** *Projeto da suite > Assinar o projeto da suite* e os comandos `eh3d-keygen` e `eh3d-sign` assinam o ramo `cad` ou o projeto inteiro com um ficheiro de chave secreta Ed25519 que é apenas lido; antes de a janela escrever algo que removeria uma assinatura, pergunta (Enter e Esc não escrevem nada); os comandos não perguntam, avisam que foi removida. O ficheiro da chave pode ter palavra-passe (a janela cria assim as chaves novas e propõe proteger uma antiga; uma palavra-passe nova tem pelo menos 12 caracteres, e uma chave que já tenha uma mais curta continua a abrir), só se memoriza o caminho da chave e a assinatura de outra chave só é substituída com acordo.
* **Cifrar um ramo:** os comandos `eh3d-encrypt` e `eh3d-decrypt` (também na janela, com uma caixa de palavra-passe) põem o ramo `cad` ou `docs/cad` do projeto da suite sob uma palavra-passe de pelo menos 12 caracteres e voltam a escrevê-lo sem cifra. A janela abre um ficheiro com um ramo cifrado pedindo a sua palavra-passe, que guarda na memória apenas enquanto o projeto está aberto (nunca num ficheiro, num registo ou nas definições) e apaga ao fechar, e ao guardar o ramo volta a ser escrito cifrado; os outros comandos leem e guardam um ramo cifrado com `--password-stdin` (os do servidor não); os nomes e tamanhos dos seus ficheiros continuam visíveis e uma palavra-passe esquecida não pode ser recuperada. A cifra não teve uma revisão independente.
* **Projetos com um histórico de operações:** a janela edita a caixa de um projeto que o tem e guarda-o sem tocar no histórico; um histórico de uma versão mais recente ou danificado abre o projeto só de leitura e diz porquê.
* **Um projeto guardado por outro programa não é escrito por cima:** a janela guarda uma marca do que abriu ou guardou; se entretanto outro programa escreveu o ficheiro `.eh3d`, não escreve nada e propõe lê-lo de novo ou guardar com outro nome.
* **Cópias de recuperação do trabalho não guardado:** de 5 em 5 minutos (`autosave.minutes`, 0 desliga) a janela escreve uma cópia junto ao desenho, nunca por cima dele, e propõe-na da próxima vez se for mais recente; ao guardar ou descartar é removida. A cópia de um ficheiro `.eh3d` cifrado também é cifrada. Um desenho sem nome é copiado para a pasta de definições do utilizador. Apenas testado pelos testes, nunca num ecrã.

## 🧩 Papel no EH3D

EH3D-PHOENIX-CAD faz parte da família PHOENIX da EH3D Fabrication Suite. O que fará, o que ainda não fará, os seus requisitos e as suas relações com outros repositórios estão escritos na pasta `docs/`.

<p align="center">
  <img src="images/screens/pt/phoenix-cad-01-box.png" alt="EH3D-PHOENIX-CAD window" width="49%">
  <img src="images/screens/pt/phoenix-cad-02-sketch.png" alt="EH3D-PHOENIX-CAD sketch" width="49%">
  <img src="images/screens/pt/phoenix-cad-03-view.png" alt="EH3D-PHOENIX-CAD view of a 3D file cut open" width="49%">
  <img src="images/screens/pt/phoenix-cad-04-signature.png" alt="EH3D-PHOENIX-CAD signing the suite project" width="49%">
</p>

## 🏛️ Arquitetura

<p align="center">
  <img src="images/architecture.svg" alt="Arquitetura de EH3D-PHOENIX-CAD: quem o usa, o que contém e de que depende" width="100%">
</p>

Como as partes deste repositório se encaixam: quem o usa, o que contém e de que depende. A imagem é desenhada a partir de `docs/architecture.json` e verificada com o código.

## 🚀 Início rápido

Precisa de Python 3.10 ou mais recente; não há nada a instalar.

```bash
python -I tools/ci_validate.py
python -I tools/make_architecture.py --check
python -I tools/make_structure.py --check --readmes
python -I -m unittest discover -s tools -p "test_*.py"
```

Para experimentar o programa (precisa de Rust; a janela precisa de `--features gui`):

```bash
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/box.phoenixproj
cargo run -p eh3d-phoenix-cad -- eh3d-save crates/eh3d-phoenix-cad/examples/box.phoenixproj job.eh3d
cargo run -p eh3d-phoenix-cad -- eh3d-info job.eh3d
cargo run -p eh3d-phoenix-cad -- eh3d-keygen --out mine.key
cargo run -p eh3d-phoenix-cad -- eh3d-sign job.eh3d --key mine.key
cargo run -p eh3d-phoenix-cad -- variants job.eh3d --check --text
cargo run -p eh3d-phoenix-cad -- variants job.eh3d --figures
cargo run -p eh3d-phoenix-cad -- variables job.eh3d --text
cargo run -p eh3d-phoenix-cad -- select job.eh3d "edges|Z"
cargo run -p eh3d-phoenix-cad -- params job.eh3d --text
cargo run -p eh3d-phoenix-cad -- panels job.eh3d faces.svg
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/plate.phoenixproj
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/frame.phoenixproj
cargo run -p eh3d-phoenix-cad -- bill crates/eh3d-phoenix-cad/examples/frame.phoenixproj
cargo run -p eh3d-phoenix-cad -- library crates/eh3d-phoenix-cad/examples/chassis.phoenixlib
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/assembly.phoenixproj
cargo run -p eh3d-phoenix-cad -- interference crates/eh3d-phoenix-cad/examples/assembly.phoenixproj
cargo run -p eh3d-phoenix-cad -- balance crates/eh3d-phoenix-cad/examples/frame.phoenixproj
cargo run -p eh3d-phoenix-cad -- sketch-export crates/eh3d-phoenix-cad/examples/box.phoenixsketch --format dxf --out box-sketch.dxf
cargo run -p eh3d-phoenix-cad -- sketch-export crates/eh3d-phoenix-cad/examples/box.phoenixsketch --format dxf --tool-diameter "1 mm" --tool-side inside --out box-path.dxf
cargo run -p eh3d-phoenix-cad -- holes crates/eh3d-phoenix-cad/examples/box.phoenixproj --tools
cargo run -p eh3d-phoenix-cad -- placements crates/eh3d-phoenix-cad/examples/assembly.phoenixproj --explode 50
cargo run -p eh3d-phoenix-cad -- clearance crates/eh3d-phoenix-cad/examples/assembly.phoenixproj
cargo run -p eh3d-phoenix-cad -- cutplan crates/eh3d-phoenix-cad/examples/frame.phoenixproj --text
cargo run -p eh3d-phoenix-cad -- holes crates/eh3d-phoenix-cad/examples/box.phoenixproj --text --lang es
cargo run -p eh3d-phoenix-cad -- balance crates/eh3d-phoenix-cad/examples/frame.phoenixproj --lang de
cargo run -p eh3d-phoenix-cad -- revolve crates/eh3d-phoenix-cad/examples/plate.phoenixproj --axis y --angle 90 --material PLA
cargo run -p eh3d-phoenix-cad -- export crates/eh3d-phoenix-cad/examples/box.phoenixproj --format stl --out box.stl
cargo run -p eh3d-phoenix-cad -- export crates/eh3d-phoenix-cad/examples/box.phoenixproj --format svg --view front --out box-front.svg
cargo run --release -p eh3d-phoenix-cad --features gui -- crates/eh3d-phoenix-cad/examples/box.phoenixproj
cargo run --release -p eh3d-phoenix-cad --features gui -- gui crates/eh3d-phoenix-cad/examples/box.phoenixproj --shot box.png
cargo run --release -p eh3d-phoenix-cad --features gui -- gui crates/eh3d-phoenix-cad/examples/box.phoenixsketch --view sketch --shot sketch.png
```

Na janela, uma secção `[key]` do ficheiro de definições (`--config`, ou `settings-phoenix-cad.cfg` na pasta do utilizador) muda as teclas das entradas dos menus, por exemplo `tools.variants = Ctrl+K` ou `none`; uma linha que fique com a tecla de outra entrada, que possa ser escrita numa caixa de texto ou que use Escape, Enter, Delete, Retrocesso ou Ctrl+A é recusada e a barra de estado diz porquê. Um projeto comum ou um ficheiro de esboço alterado por outro programa não é substituído sem uma segunda gravação. **Ferramentas > Avisar-me de novas versões** (desligado até o ligar) pergunta ao GitHub, no máximo uma vez por dia, qual é a última release e verifica o seu registo assinado; não transfere nem instala nada e não envia nada sobre si nem sobre os seus ficheiros.

## 🧪 Testes

A biblioteca Rust tem 2346 testes (`cargo test`) e a base tem 4 (`python -I -m unittest discover -s tools -p "test_*.py"`); todos passam num computador. A CI executa a verificação do repositório, a das imagens, os testes da base e, para o código Rust, a verificação de formato, o clippy com avisos como erros e os testes em Linux e Windows, e verifica também a janela com o clippy (`--features gui`). O número acima conta também os exemplos da documentação, e a CI falha quando os README indicam outro.

## 🏗️ Compilação e publicação

A versão vive no ficheiro `VERSION` e em `eh3d.project.json`, e cada versão tem a sua entrada em [CHANGELOG.md](CHANGELOG.md). O programa compila-se com `cargo build --release` (a janela com `--features gui`); as versões são publicadas no GitHub.

## 📂 Estrutura do repositório

<p align="center">
  <img src="images/repository-structure.svg" alt="Estrutura do repositório EH3D-PHOENIX-CAD" width="100%">
</p>

<details>
<summary>Versão em texto da árvore</summary>

```text
EH3D-PHOENIX-CAD/
├── docs/
│   ├── architecture.json structure.json         os dados das duas imagens
│   ├── SCOPE.md REQUIREMENTS.md                 o que está planeado e os seus requisitos
│   ├── DEPENDENCIES.md THREAT_MODEL.md          relações com outros repositórios e modelo de ameaças
│   ├── DECISIONS.md STATUS.md                   decisões que se aplicam aqui e estado honesto
│   ├── NOT_YET.md RULES.md                      ideias para mais tarde e regras para escrever código
│   ├── ERROR_CODES.md                           os códigos de diagnóstico PHOENIX-<ÁREA>-<NNN>
│   ├── EXPRESSIONS.md                           a linguagem das fórmulas dos parâmetros
│   ├── PROJECT_DOMAIN.md                        a receita da caixa no ficheiro de projeto
│   ├── SKETCH.md                                o esboço 2D: restrições, solucionador, ficheiro de projeto e extrusões
│   ├── HISTORY.md                               o histórico como grafo, os sólidos de prismas e o crate do solver
│   ├── DRAWING.md                               as folhas de desenho: vistas, cotas, balões e camadas
│   ├── CATALOG.md                               o catálogo de peças: bibliotecas, lista de materiais e de corte
│   ├── ASSEMBLY.md                              montagens simples: restrições e interferências
│   ├── BOARD_INTERCHANGE.md                     a placa e a caixa num ficheiro .eh3d
│   ├── EXPORT.md                                as exportações: sólido STL, desenhos DXF e SVG
│   └── adr/                                     os registos das decisões aceites
├── Cargo.toml Cargo.lock                        o espaço de trabalho Rust e as suas dependências fixadas
├── rust-toolchain.toml                          a toolchain de Rust fixada
├── crates/                                      modelo: caixa, peças, esboços, histórico, solver, script, janela
├── AGENTS.md                                    regras para quem altera o repositório
├── tools/                                       a verificação do repositório, os seus testes e as ferramentas das imagens
├── images/                                      banner e as imagens de Arquitetura e Estrutura do repositório
├── .github/                                     fluxos de CI e do painel, modelos de issues e pull requests
├── eh3d.project.json                            manifesto: versão, papel, maturidade e comando de compilação
├── VERSION                                      a versão do repositório
├── CHANGELOG.md                                 o que mudou em cada versão
├── SECURITY.md SUPPORT.md                       como comunicar uma vulnerabilidade e onde perguntar
└── CONTRIBUTING.md CODE_OF_CONDUCT.md LICENSE   como contribuir, o código de conduta e a licença
```

</details>

## 🗺️ Roteiro e limites conhecidos

**Limites conhecidos hoje**

* Código inicial: o modelo de uma caixa com os seus esboços, extrusões e cavidades, experimentado com modelos feitos pelos seus próprios testes; nada foi executado numa máquina e nenhum requisito está validado.

**A seguir**

* Fazer a ferramenta de placas ler e escrever o domínio mecânico do formato de projeto, abrir o ficheiro STEP num programa de CAD e depois alargar as montagens para além das restrições ao longo de um eixo e comparar a estimativa das alhetas de arrefecimento com uma medição, cada um com os seus testes.

## 🌍 Idiomas

O README e os textos existem em inglês, espanhol, francês, italiano, alemão, chinês, japonês e português europeu.

## 🔗 Projetos relacionados

* [EH3D-DOCS](https://github.com/JuanenRac/EH3D-DOCS): o mapa da suite, a sua arquitetura, as convenções e as verificações partilhadas
* [EH3D-COMMON](https://github.com/JuanenRac/EH3D-COMMON): a identidade de objeto (UUID v7) que os furos usam; mais tarde o contentor de projeto e a crate de diagnóstico
* [EH3D-CORE-LIBS](https://github.com/JuanenRac/EH3D-CORE-LIBS): a geometria 2D cujo desvio compensa o raio de uma ferramenta no desenho de um esboço
* Relações planeadas, ainda por construir (EH3D-PHOENIX-PCB, EH3D-THERMAL-LAB): ver [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md)

## 📚 Documentação

* [As convenções da suite](https://github.com/JuanenRac/EH3D-DOCS/blob/main/docs/CONVENTIONS.md)
* [Registo de alterações](CHANGELOG.md)
* [Âmbito, requisitos, dependências, modelo de ameaças e decisões](docs/SCOPE.md)
* [A ligação ao servidor EH3D: projetos e relatórios guardados nele](docs/SERVER.md)
* [A placa e a caixa num projeto da suíte (`.eh3d`)](docs/BOARD_INTERCHANGE.md)

## 🤝 Contribuir e comunidade

* Antes de um pull request, execute `python -I tools/ci_validate.py` e os testes da base: tudo tem de passar. Consulte [CONTRIBUTING.md](CONTRIBUTING.md) e o [código de conduta](CODE_OF_CONDUCT.md).
* O README existe em oito idiomas: uma alteração ao texto faz-se nos oito ficheiros, e as duas imagens são desenhadas a partir de `docs/architecture.json` e `docs/structure.json` com `tools/make_architecture.py` e `tools/make_structure.py`.
* Comunique uma vulnerabilidade em privado: [SECURITY.md](SECURITY.md). Perguntas, ideias e relatórios: electrohobby3d@gmail.com ([SUPPORT.md](SUPPORT.md)).

## 👤 AUTOR

**JuanenRac (Electro Hobby 3D)** · electrohobby3d@gmail.com

## 📜 LICENÇA

Software: GPL-3.0-or-later. Ver [LICENSE](LICENSE). Os projetos de hardware da suite usam a CERN OHL-S.
