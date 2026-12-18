// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/messages.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The text of every diagnostic in the eight languages of the suite.
//!
//! A program shows the text of `diag.<code>` in the language of the person; the code itself
//! (`PHOENIX-CAD-NNN`) is never translated. A test checks that every code of the registry has a
//! text in every language and that the English text is the title of the registry.

/// The languages, in the order of the texts: English, Spanish, German, French, Italian, Japanese,
/// Chinese and European Portuguese.
pub const LANGUAGES: [&str; 8] = ["en", "es", "de", "fr", "it", "ja", "zh", "pt"];

type Row = (&'static str, [&'static str; 8]);

/// The texts by code.
const TEXTS: &[Row] = &[
    (
        "PHOENIX-CAD-001",
        [
            "Length outside the mechanical range",
            "Longitud fuera del rango mecánico",
            "Länge außerhalb des mechanischen Bereichs",
            "Longueur hors de la plage mécanique",
            "Lunghezza fuori dall'intervallo meccanico",
            "長さが機構の範囲外です",
            "长度超出机械范围",
            "Comprimento fora do intervalo mecânico",
        ],
    ),
    (
        "PHOENIX-CAD-002",
        [
            "Parameter is not positive",
            "El parámetro no es positivo",
            "Der Parameter ist nicht positiv",
            "Le paramètre n'est pas positif",
            "Il parametro non è positivo",
            "パラメータが正の値ではありません",
            "参数不是正数",
            "O parâmetro não é positivo",
        ],
    ),
    (
        "PHOENIX-CAD-003",
        [
            "Hole outside its face",
            "Agujero fuera de su cara",
            "Bohrung außerhalb ihrer Fläche",
            "Trou en dehors de sa face",
            "Foro fuori dalla sua faccia",
            "穴が面の外にあります",
            "孔位于其面之外",
            "Furo fora da sua face",
        ],
    ),
    (
        "PHOENIX-CAD-004",
        [
            "Holes too close",
            "Agujeros demasiado cerca",
            "Bohrungen zu nah beieinander",
            "Trous trop proches",
            "Fori troppo vicini",
            "穴が近すぎます",
            "孔距过近",
            "Furos demasiado próximos",
        ],
    ),
    (
        "PHOENIX-CAD-005",
        [
            "Hole or post id used twice or unknown",
            "Identificador de agujero o de poste repetido o desconocido",
            "Bohrungs- oder Pfosten-ID doppelt verwendet oder unbekannt",
            "Identifiant de trou ou de colonnette en double ou inconnu",
            "Identificatore di foro o di colonnina usato due volte o sconosciuto",
            "穴または支柱の ID が重複しているか不明です",
            "孔或立柱的标识重复或未知",
            "Identificador de furo ou de poste repetido ou desconhecido",
        ],
    ),
    (
        "PHOENIX-CAD-006",
        [
            "Angle outside the range",
            "Ángulo fuera de rango",
            "Winkel außerhalb des Bereichs",
            "Angle hors de la plage",
            "Angolo fuori intervallo",
            "角度が範囲外です",
            "角度超出范围",
            "Ângulo fora do intervalo",
        ],
    ),
    (
        "PHOENIX-CAD-007",
        [
            "Count or ratio outside its range",
            "Cantidad o proporción fuera de rango",
            "Anzahl oder Verhältnis außerhalb des Bereichs",
            "Nombre ou rapport hors de la plage",
            "Conteggio o rapporto fuori intervallo",
            "個数または比率が範囲外です",
            "数量或比例超出范围",
            "Contagem ou razão fora do intervalo",
        ],
    ),
    (
        "PHOENIX-CAD-008",
        [
            "Number with a unit not understood",
            "No se entiende el número con su unidad",
            "Zahl mit Einheit nicht verstanden",
            "Nombre avec unité non compris",
            "Numero con unità non compreso",
            "単位付きの数値を解釈できません",
            "无法理解带单位的数字",
            "Número com unidade não compreendido",
        ],
    ),
    (
        "PHOENIX-CAD-009",
        [
            "Integer calculation overflows",
            "El cálculo entero se desborda",
            "Ganzzahlberechnung läuft über",
            "Le calcul entier déborde",
            "Il calcolo intero va in overflow",
            "整数計算がオーバーフローします",
            "整数计算溢出",
            "O cálculo inteiro excede o limite",
        ],
    ),
    (
        "PHOENIX-CAD-010",
        [
            "Reference to an element that does not exist",
            "Referencia a un elemento que no existe",
            "Verweis auf ein nicht vorhandenes Element",
            "Référence à un élément inexistant",
            "Riferimento a un elemento inesistente",
            "存在しない要素への参照です",
            "引用了不存在的元素",
            "Referência a um elemento que não existe",
        ],
    ),
    (
        "PHOENIX-CAD-011",
        [
            "Settings not valid",
            "Ajustes no válidos",
            "Einstellungen ungültig",
            "Réglages non valides",
            "Impostazioni non valide",
            "設定が無効です",
            "设置无效",
            "Definições inválidas",
        ],
    ),
    (
        "PHOENIX-CAD-012",
        [
            "File cannot be read or written",
            "No se puede leer o escribir el archivo",
            "Datei kann nicht gelesen oder geschrieben werden",
            "Le fichier ne peut pas être lu ou écrit",
            "Impossibile leggere o scrivere il file",
            "ファイルを読み書きできません",
            "无法读取或写入文件",
            "Não é possível ler ou escrever o ficheiro",
        ],
    ),
    (
        "PHOENIX-CAD-013",
        [
            "Dependency cycle",
            "Ciclo de dependencias",
            "Abhängigkeitszyklus",
            "Cycle de dépendances",
            "Ciclo di dipendenze",
            "依存関係の循環です",
            "依赖循环",
            "Ciclo de dependências",
        ],
    ),
    (
        "PHOENIX-CAD-014",
        [
            "Unknown name or id",
            "Nombre o identificador desconocido",
            "Unbekannter Name oder unbekannte ID",
            "Nom ou identifiant inconnu",
            "Nome o identificatore sconosciuto",
            "不明な名前または ID です",
            "未知的名称或标识",
            "Nome ou identificador desconhecido",
        ],
    ),
    (
        "PHOENIX-CAD-015",
        [
            "Name or id already used",
            "Nombre o identificador ya usado",
            "Name oder ID bereits vergeben",
            "Nom ou identifiant déjà utilisé",
            "Nome o identificatore già in uso",
            "名前または ID は既に使われています",
            "名称或标识已被使用",
            "Nome ou identificador já utilizado",
        ],
    ),
    (
        "PHOENIX-CAD-016",
        [
            "Object still in use",
            "El objeto todavía se usa",
            "Objekt wird noch verwendet",
            "Objet encore utilisé",
            "Oggetto ancora in uso",
            "オブジェクトはまだ使用されています",
            "对象仍在使用中",
            "O objeto ainda está em uso",
        ],
    ),
    (
        "PHOENIX-CAD-017",
        [
            "Name not valid",
            "Nombre no válido",
            "Name ungültig",
            "Nom non valide",
            "Nome non valido",
            "名前が無効です",
            "名称无效",
            "Nome inválido",
        ],
    ),
    (
        "PHOENIX-CAD-018",
        [
            "Project file not valid",
            "Archivo de proyecto no válido",
            "Projektdatei ungültig",
            "Fichier de projet non valide",
            "File di progetto non valido",
            "プロジェクトファイルが無効です",
            "项目文件无效",
            "Ficheiro de projeto inválido",
        ],
    ),
    (
        "PHOENIX-CAD-019",
        [
            "Edge treatment not valid",
            "Tratamiento de arista no válido",
            "Kantenbehandlung ungültig",
            "Traitement d'arête non valide",
            "Trattamento dello spigolo non valido",
            "エッジ処理が無効です",
            "边缘处理无效",
            "Tratamento de aresta inválido",
        ],
    ),
    (
        "PHOENIX-CAD-020",
        [
            "Hole shape not valid",
            "Forma de agujero no válida",
            "Bohrungsform ungültig",
            "Forme de trou non valide",
            "Forma del foro non valida",
            "穴の形状が無効です",
            "孔的形状无效",
            "Forma de furo inválida",
        ],
    ),
    (
        "PHOENIX-CAD-021",
        [
            "Screw size not in the table",
            "Tamaño de tornillo que no está en la tabla",
            "Schraubengröße nicht in der Tabelle",
            "Taille de vis absente du tableau",
            "Misura di vite non presente nella tabella",
            "ねじのサイズが表にありません",
            "螺钉规格不在表中",
            "Tamanho de parafuso que não está na tabela",
        ],
    ),
    (
        "PHOENIX-CAD-022",
        [
            "Shape not drawn by this export",
            "Forma que esta exportación no dibuja",
            "Form, die dieser Export nicht zeichnet",
            "Forme que cet export ne dessine pas",
            "Forma che questa esportazione non disegna",
            "この書き出しでは描画されない形状です",
            "此导出不绘制的形状",
            "Forma que esta exportação não desenha",
        ],
    ),
    (
        "PHOENIX-CAD-023",
        [
            "Expression not valid",
            "Expresión no válida",
            "Ausdruck ungültig",
            "Expression non valide",
            "Espressione non valida",
            "式が無効です",
            "表达式无效",
            "Expressão inválida",
        ],
    ),
    (
        "PHOENIX-CAD-024",
        [
            "Expression cannot be evaluated",
            "No se puede evaluar la expresión",
            "Ausdruck kann nicht ausgewertet werden",
            "L'expression ne peut pas être évaluée",
            "Impossibile valutare l'espressione",
            "式を評価できません",
            "无法计算表达式",
            "Não é possível avaliar a expressão",
        ],
    ),
    (
        "PHOENIX-CAD-025",
        [
            "Expression limit exceeded",
            "Se supera un límite de la expresión",
            "Grenze des Ausdrucks überschritten",
            "Limite de l'expression dépassée",
            "Limite dell'espressione superato",
            "式の上限を超えました",
            "超出表达式限制",
            "Limite da expressão excedido",
        ],
    ),
    (
        "PHOENIX-CAD-026",
        [
            "Expression arithmetic overflows",
            "La aritmética de la expresión se desborda",
            "Die Arithmetik des Ausdrucks läuft über",
            "L'arithmétique de l'expression déborde",
            "L'aritmetica dell'espressione va in overflow",
            "式の演算がオーバーフローします",
            "表达式运算溢出",
            "A aritmética da expressão excede o limite",
        ],
    ),
    (
        "PHOENIX-CAD-027",
        [
            "Post shape not valid",
            "Forma de poste no válida",
            "Pfostenform ungültig",
            "Forme de colonnette non valide",
            "Forma della colonnina non valida",
            "支柱の形状が無効です",
            "立柱的形状无效",
            "Forma de poste inválida",
        ],
    ),
    (
        "PHOENIX-CAD-028",
        [
            "Post meets a wall, a post or a hole",
            "El poste choca con una pared, otro poste o un agujero",
            "Pfosten stößt an eine Wand, einen Pfosten oder eine Bohrung",
            "La colonnette touche une paroi, une colonnette ou un trou",
            "La colonnina urta una parete, una colonnina o un foro",
            "支柱が壁、別の支柱、または穴に干渉しています",
            "立柱与墙壁、其他立柱或孔发生冲突",
            "O poste choca com uma parede, outro poste ou um furo",
        ],
    ),
    (
        "PHOENIX-CAD-029",
        [
            "Post too high for the space above it",
            "Poste demasiado alto para el espacio que tiene encima",
            "Pfosten zu hoch für den Raum darüber",
            "Colonnette trop haute pour l'espace au-dessus",
            "Colonnina troppo alta per lo spazio sopra di essa",
            "支柱が上の空間に対して高すぎます",
            "立柱对于上方空间过高",
            "Poste demasiado alto para o espaço acima dele",
        ],
    ),
    (
        "PHOENIX-CAD-030",
        [
            "Lid fixing not valid",
            "Fijación de la tapa no válida",
            "Deckelbefestigung ungültig",
            "Fixation du couvercle non valide",
            "Fissaggio del coperchio non valido",
            "蓋の固定が無効です",
            "盖子的固定方式无效",
            "Fixação da tampa inválida",
        ],
    ),
    (
        "PHOENIX-CAD-031",
        [
            "Sketch element not valid",
            "Elemento del croquis no válido",
            "Skizzenelement ungültig",
            "Élément de l'esquisse non valide",
            "Elemento dello schizzo non valido",
            "スケッチ要素が無効です",
            "草图元素无效",
            "Elemento do esboço inválido",
        ],
    ),
    (
        "PHOENIX-CAD-032",
        [
            "Sketch constraint not valid",
            "Restricción del croquis no válida",
            "Skizzenbedingung ungültig",
            "Contrainte de l'esquisse non valide",
            "Vincolo dello schizzo non valido",
            "スケッチ拘束が無効です",
            "草图约束无效",
            "Restrição do esboço inválida",
        ],
    ),
    (
        "PHOENIX-CAD-033",
        [
            "Sketch over-constrained",
            "Croquis sobrerrestringido",
            "Skizze überbestimmt",
            "Esquisse sur-contrainte",
            "Schizzo sovravincolato",
            "スケッチが過拘束です",
            "草图过约束",
            "Esboço sobrerrestringido",
        ],
    ),
    (
        "PHOENIX-CAD-034",
        [
            "Sketch solver did not converge",
            "El solucionador del croquis no converge",
            "Der Skizzenlöser konvergiert nicht",
            "Le solveur de l'esquisse ne converge pas",
            "Il risolutore dello schizzo non converge",
            "スケッチのソルバーが収束しません",
            "草图求解器未收敛",
            "O solucionador do esboço não converge",
        ],
    ),
    (
        "PHOENIX-CAD-035",
        [
            "Sketch file not valid",
            "Fichero del croquis no válido",
            "Skizzendatei ungültig",
            "Fichier de l'esquisse non valide",
            "File dello schizzo non valido",
            "スケッチファイルが無効です",
            "草图文件无效",
            "Ficheiro do esboço inválido",
        ],
    ),
    (
        "PHOENIX-CAD-036",
        [
            "Profile of the sketch not valid",
            "Perfil del croquis no válido",
            "Profil der Skizze ungültig",
            "Profil de l'esquisse non valide",
            "Profilo dello schizzo non valido",
            "スケッチのプロファイルが無効です",
            "草图轮廓无效",
            "Perfil do esboço inválido",
        ],
    ),
    (
        "PHOENIX-CAD-037",
        [
            "Extrusion or pocket not valid",
            "Extrusión o vaciado no válido",
            "Extrusion oder Tasche ungültig",
            "Extrusion ou poche non valide",
            "Estrusione o tasca non valida",
            "押し出しまたはポケットが無効です",
            "拉伸或切除无效",
            "Extrusão ou cavidade inválida",
        ],
    ),
    (
        "PHOENIX-CAD-038",
        [
            "Measurement not valid",
            "Medición no válida",
            "Messung ungültig",
            "Mesure non valide",
            "Misura non valida",
            "測定が無効です",
            "测量无效",
            "Medição inválida",
        ],
    ),
    (
        "PHOENIX-CAD-039",
        [
            "Drag not possible",
            "Arrastre no posible",
            "Ziehen nicht möglich",
            "Déplacement impossible",
            "Trascinamento non possibile",
            "ドラッグできません",
            "无法拖动",
            "Arrastamento impossível",
        ],
    ),
    (
        "PHOENIX-CAD-040",
        [
            "File exists and was not written over",
            "El fichero existe y no se sobrescribió",
            "Datei vorhanden und nicht überschrieben",
            "Le fichier existe et n'a pas été écrasé",
            "Il file esiste e non è stato sovrascritto",
            "ファイルが存在するため上書きしませんでした",
            "文件已存在，未覆盖",
            "O ficheiro existe e não foi substituído",
        ],
    ),
    (
        "PHOENIX-CAD-041",
        [
            "Export not possible",
            "Exportación no posible",
            "Export nicht möglich",
            "Exportation impossible",
            "Esportazione non possibile",
            "エクスポートできません",
            "无法导出",
            "Exportação impossível",
        ],
    ),
    (
        "PHOENIX-CAD-042",
        [
            "Pattern not valid",
            "Patrón no válido",
            "Muster ungültig",
            "Motif non valide",
            "Schema non valido",
            "パターンが無効です",
            "阵列无效",
            "Padrão inválido",
        ],
    ),
    (
        "PHOENIX-CAD-043",
        [
            "Cooling fins not valid",
            "Aletas de refrigeración no válidas",
            "Kühlrippen ungültig",
            "Ailettes de refroidissement non valides",
            "Alette di raffreddamento non valide",
            "冷却フィンが無効です",
            "散热片无效",
            "Alhetas de arrefecimento inválidas",
        ],
    ),
    (
        "PHOENIX-CAD-044",
        [
            "Library of parts not valid",
            "Biblioteca de piezas no válida",
            "Teilebibliothek ungültig",
            "Bibliothèque de pièces non valide",
            "Libreria di parti non valida",
            "部品ライブラリが無効です",
            "零件库无效",
            "Biblioteca de peças inválida",
        ],
    ),
    (
        "PHOENIX-CAD-045",
        [
            "Part not valid",
            "Pieza no válida",
            "Teil ungültig",
            "Pièce non valide",
            "Parte non valida",
            "部品が無効です",
            "零件无效",
            "Peça inválida",
        ],
    ),
    (
        "PHOENIX-CAD-046",
        [
            "Assembly not valid",
            "Ensamblaje no válido",
            "Baugruppe ungültig",
            "Assemblage non valide",
            "Assieme non valido",
            "アセンブリが無効です",
            "装配无效",
            "Montagem inválida",
        ],
    ),
    (
        "PHOENIX-CAD-047",
        [
            "Parts interfere",
            "Las piezas interfieren",
            "Teile durchdringen sich",
            "Les pièces s'interpénètrent",
            "Le parti si interferiscono",
            "部品が干渉しています",
            "零件相互干涉",
            "As peças interferem",
        ],
    ),
    (
        "PHOENIX-CAD-048",
        [
            "Shape the solid cannot be made of",
            "Forma con la que no se puede hacer el sólido",
            "Form, aus der sich der Körper nicht bilden lässt",
            "Forme dont le solide ne peut pas être fait",
            "Forma con cui non si può fare il solido",
            "ソリッドを作れない形状です",
            "无法生成实体的形状",
            "Forma de que o sólido não pode ser feito",
        ],
    ),
    (
        "PHOENIX-CAD-049",
        [
            "Solid does not match the model",
            "El sólido no coincide con el modelo",
            "Körper stimmt nicht mit dem Modell überein",
            "Le solide ne correspond pas au modèle",
            "Il solido non corrisponde al modello",
            "ソリッドがモデルと一致しません",
            "实体与模型不一致",
            "O sólido não corresponde ao modelo",
        ],
    ),
    (
        "PHOENIX-CAD-050",
        [
            "Export above the limits",
            "Exportación por encima de los límites",
            "Export über den Grenzwerten",
            "Exportation au-dessus des limites",
            "Esportazione oltre i limiti",
            "エクスポートが上限を超えています",
            "导出超出限制",
            "Exportação acima dos limites",
        ],
    ),
    (
        "PHOENIX-CAD-051",
        [
            "History of features not valid",
            "Historial de operaciones no válido",
            "Verlauf der Operationen ungültig",
            "Historique des opérations non valide",
            "Cronologia delle operazioni non valida",
            "操作履歴が正しくありません",
            "操作历史无效",
            "Histórico de operações inválido",
        ],
    ),
    (
        "PHOENIX-CAD-052",
        [
            "Feature could not be built",
            "No se pudo construir la operación",
            "Die Operation konnte nicht aufgebaut werden",
            "L'opération n'a pas pu être construite",
            "Impossibile costruire l'operazione",
            "操作を構築できませんでした",
            "无法构建该操作",
            "Não foi possível construir a operação",
        ],
    ),
    (
        "PHOENIX-CAD-053",
        [
            "Solid of prisms beyond the limits",
            "Sólido de prismas por encima de los límites",
            "Körper aus Quadern über den Grenzen",
            "Solide de prismes au-delà des limites",
            "Solido di prismi oltre i limiti",
            "角柱ソリッドが上限を超えています",
            "棱柱实体超出限制",
            "Sólido de prismas acima dos limites",
        ],
    ),
    (
        "PHOENIX-CAD-054",
        [
            "Drawing sheet not valid",
            "Hoja de plano no válida",
            "Zeichenblatt ungültig",
            "Feuille de plan non valide",
            "Foglio di disegno non valido",
            "図面シートが正しくありません",
            "图纸页无效",
            "Folha de desenho inválida",
        ],
    ),
    (
        "PHOENIX-CAD-055",
        [
            "Dimension without the thing it measures",
            "Cota sin el elemento que mide",
            "Maß ohne das Element, das es misst",
            "Cote sans l'élément qu'elle mesure",
            "Quota senza l'elemento che misura",
            "寸法が測定対象を失っています",
            "尺寸失去了所测量的对象",
            "Cota sem o elemento que mede",
        ],
    ),
    (
        "PHOENIX-CAD-056",
        [
            "Dimension not valid",
            "Cota no válida",
            "Maß ungültig",
            "Cote non valide",
            "Quota non valida",
            "寸法が正しくありません",
            "尺寸无效",
            "Cota inválida",
        ],
    ),
    (
        "PHOENIX-CAD-057",
        [
            "Balloon without its part",
            "Globo sin su pieza",
            "Positionsnummer ohne ihr Teil",
            "Bulle sans sa pièce",
            "Pallino senza il suo pezzo",
            "バルーンの部品がありません",
            "气球缺少对应零件",
            "Balão sem a sua peça",
        ],
    ),
    (
        "PHOENIX-CAD-058",
        [
            "Tolerance not valid",
            "Tolerancia no válida",
            "Toleranz ungültig",
            "Tolérance non valide",
            "Tolleranza non valida",
            "公差が正しくありません",
            "公差无效",
            "Tolerância inválida",
        ],
    ),
    (
        "PHOENIX-CAD-059",
        [
            "Section or detail not valid",
            "Sección o detalle no válido",
            "Schnitt oder Detail ungültig",
            "Coupe ou détail non valide",
            "Sezione o dettaglio non valido",
            "断面または詳細が正しくありません",
            "剖视或局部放大无效",
            "Corte ou pormenor inválido",
        ],
    ),
    (
        "PHOENIX-CAD-060",
        [
            "Revision not valid",
            "Revisión no válida",
            "Revision ungültig",
            "Révision non valide",
            "Revisione non valida",
            "改訂が正しくありません",
            "修订无效",
            "Revisão inválida",
        ],
    ),
    (
        "PHOENIX-CAD-061",
        [
            "Broken view not valid",
            "Vista rota no válida",
            "Unterbrochene Ansicht ungültig",
            "Vue interrompue non valide",
            "Vista interrotta non valida",
            "破断ビューが正しくありません",
            "断裂视图无效",
            "Vista interrompida inválida",
        ],
    ),
    (
        "PHOENIX-CAD-062",
        [
            "Note not valid",
            "Nota no válida",
            "Notiz ungültig",
            "Note non valide",
            "Nota non valida",
            "注記が正しくありません",
            "注释无效",
            "Nota inválida",
        ],
    ),
    (
        "PHOENIX-CAD-063",
        [
            "Attribute not valid",
            "Atributo no válido",
            "Attribut ungültig",
            "Attribut non valide",
            "Attributo non valido",
            "属性が正しくありません",
            "属性无效",
            "Atributo inválido",
        ],
    ),
    (
        "PHOENIX-CAD-064",
        [
            "Project file of the suite refused",
            "Archivo de proyecto de la suite rechazado",
            "Projektdatei der Suite abgelehnt",
            "Fichier de projet de la suite refusé",
            "File di progetto della suite rifiutato",
            "スイートのプロジェクトファイルが拒否されました",
            "套件项目文件被拒绝",
            "Ficheiro de projeto da suíte recusado",
        ],
    ),
    (
        "PHOENIX-CAD-065",
        [
            "Branch of the suite file not usable",
            "Rama del archivo de la suite no utilizable",
            "Zweig der Suite-Datei nicht verwendbar",
            "Branche du fichier de la suite inutilisable",
            "Ramo del file della suite non utilizzabile",
            "スイートファイルのブランチを使用できません",
            "套件文件的分支不可用",
            "Ramo do ficheiro da suíte não utilizável",
        ],
    ),
    (
        "PHOENIX-CAD-066",
        [
            "Board data not valid",
            "Datos de la placa no válidos",
            "Platinendaten ungültig",
            "Données de la carte non valides",
            "Dati della scheda non validi",
            "基板データが正しくありません",
            "电路板数据无效",
            "Dados da placa inválidos",
        ],
    ),
    (
        "PHOENIX-CAD-067",
        [
            "Selector not valid",
            "Selector no válido",
            "Auswahlausdruck ungültig",
            "Sélecteur non valide",
            "Selettore non valido",
            "セレクターが正しくありません",
            "选择器无效",
            "Seletor inválido",
        ],
    ),
    (
        "PHOENIX-CAD-068",
        [
            "Board does not fit the box",
            "La placa no cabe en la caja",
            "Platine passt nicht in das Gehäuse",
            "La carte ne tient pas dans le boîtier",
            "La scheda non entra nel contenitore",
            "基板が筐体に収まりません",
            "电路板装不进外壳",
            "A placa não cabe na caixa",
        ],
    ),
    (
        "PHOENIX-CAD-069",
        [
            "Flat layout not possible",
            "Disposición plana imposible",
            "Flache Anordnung nicht möglich",
            "Mise à plat impossible",
            "Disposizione piana non possibile",
            "平面配置ができません",
            "无法平面排版",
            "Disposição plana impossível",
        ],
    ),
    (
        "PHOENIX-CAD-070",
        [
            "STEP solid with the material on an undecided side",
            "Sólido STEP con el material en un lado sin decidir",
            "STEP-Körper mit dem Material auf einer nicht entschiedenen Seite",
            "Solide STEP dont la matière est d'un côté indécis",
            "Solido STEP con il materiale su un lato non deciso",
            "材料の側が決まらない STEP ソリッド",
            "STEP 实体的材料所在一侧无法确定",
            "Sólido STEP com o material num lado por decidir",
        ],
    ),
    (
        "PHOENIX-CAD-071",
        [
            "STEP round face not read as a whole",
            "Cara redonda de STEP no leída como un todo",
            "Runde STEP-Fläche nicht als Ganzes gelesen",
            "Face ronde STEP non lue comme un tout",
            "Faccia tonda STEP non letta come un tutto",
            "STEP の丸い面を全体として読めません",
            "STEP 圆形面无法作为整体读取",
            "Face redonda de STEP não lida como um todo",
        ],
    ),
    (
        "PHOENIX-CAD-072",
        [
            "STEP B-spline curve or surface not valid",
            "Curva o superficie B-spline de STEP no válida",
            "STEP-B-Spline-Kurve oder -Fläche nicht gültig",
            "Courbe ou surface B-spline STEP non valide",
            "Curva o superficie B-spline STEP non valida",
            "STEP の B スプライン曲線または曲面が正しくありません",
            "STEP B 样条曲线或曲面无效",
            "Curva ou superfície B-spline de STEP inválida",
        ],
    ),
    (
        "PHOENIX-CAD-073",
        [
            "STEP B-spline beyond the limits",
            "B-spline de STEP por encima de los límites",
            "STEP-B-Spline über den Grenzen",
            "B-spline STEP au-delà des limites",
            "B-spline STEP oltre i limiti",
            "STEP の B スプラインが上限を超えています",
            "STEP B 样条超出限制",
            "B-spline de STEP acima dos limites",
        ],
    ),
    (
        "PHOENIX-CAD-074",
        [
            "Script not valid or not allowed",
            "Guion no válido o no permitido",
            "Skript ungültig oder nicht erlaubt",
            "Script non valide ou non autorisé",
            "Script non valido o non consentito",
            "スクリプトが正しくないか、許可されていません",
            "脚本无效或不被允许",
            "Guião inválido ou não permitido",
        ],
    ),
    (
        "PHOENIX-CAD-075",
        [
            "Script beyond the limits",
            "Guion por encima de los límites",
            "Skript über den Grenzen",
            "Script au-delà des limites",
            "Script oltre i limiti",
            "スクリプトが上限を超えています",
            "脚本超出限制",
            "Guião acima dos limites",
        ],
    ),
];

/// The text of a diagnostic in a language (`en`, `es`, `de`, `fr`, `it`, `ja`, `zh` or `pt`), or
/// `None` when the code or the language is unknown.
pub fn message(code: &str, language: &str) -> Option<&'static str> {
    let column = LANGUAGES.iter().position(|l| *l == language)?;
    TEXTS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, texts)| texts[column])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::REGISTRY;

    #[test]
    fn every_code_has_a_text_in_every_language_and_nothing_else_does() {
        assert_eq!(TEXTS.len(), REGISTRY.len());
        for (code, title) in REGISTRY {
            let row = TEXTS
                .iter()
                .find(|(c, _)| c == code)
                .unwrap_or_else(|| panic!("{code} has no text"));
            assert_eq!(row.1[0], *title, "{code}: English is the registry title");
            for (i, text) in row.1.iter().enumerate() {
                assert!(!text.trim().is_empty(), "{code} {}", LANGUAGES[i]);
            }
        }
        for (code, _) in TEXTS {
            assert!(REGISTRY.iter().any(|(c, _)| c == code), "{code}");
        }
    }

    #[test]
    fn each_translation_differs_from_the_english_and_the_asian_ones_are_not_ascii() {
        for (code, texts) in TEXTS {
            for (i, text) in texts.iter().enumerate().skip(1) {
                assert_ne!(*text, texts[0], "{code} {}", LANGUAGES[i]);
            }
            for i in [5, 6] {
                assert!(!texts[i].is_ascii(), "{code} {}", LANGUAGES[i]);
            }
        }
    }

    #[test]
    fn the_text_is_found_by_code_and_language() {
        assert_eq!(
            message("PHOENIX-CAD-004", "de"),
            Some("Bohrungen zu nah beieinander")
        );
        assert_eq!(message("PHOENIX-CAD-004", "en"), Some("Holes too close"));
        assert_eq!(message("PHOENIX-CAD-004", "xx"), None);
        assert_eq!(message("PHOENIX-CAD-999", "en"), None);
    }

    #[test]
    fn the_portuguese_is_the_one_of_portugal() {
        // the words of Brazil would be arquivo, configurações and tela
        let all: String = TEXTS.iter().flat_map(|(_, t)| t[7].chars()).collect();
        assert!(!all.contains("arquivo"));
        assert!(TEXTS.iter().any(|(_, t)| t[7].contains("ficheiro")));
        assert!(TEXTS.iter().any(|(_, t)| t[7].contains("Definições")));
    }
}
