// =============================================================================
// EH3D-PHOENIX-CAD - crates/eh3d-phoenix-cad/src/toolbox.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
// SPDX-License-Identifier: GPL-3.0-or-later
//! Every command of the program as data, so that the window can offer each one as a form: what it is called in the eight languages, what it
//! asks for and how the line of arguments is made from what was filled in. The window runs the program itself with that line, so a command of
//! the window does exactly what the command of a terminal does. The functions that do not exist yet are listed here too, to be shown off.

use crate::lang::Lang;

/// Words in the order English, Spanish, Italian, German, French, Portuguese (of Portugal), Chinese and Japanese.
pub type Words = [&'static str; 8];

/// The words in a language.
pub fn say(words: &Words, lang: Lang) -> &'static str {
    let at = match lang {
        Lang::En => 0,
        Lang::Es => 1,
        Lang::It => 2,
        Lang::De => 3,
        Lang::Fr => 4,
        Lang::Pt => 5,
        Lang::Zh => 6,
        Lang::Ja => 7,
    };
    words[at]
}

/// What a field of a form holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// A file to read; the project of the window is proposed when its extension is listed.
    File(&'static str),
    /// A file or a folder to write.
    Out,
    /// A text.
    Text,
    /// Several words, each an argument of its own.
    Several,
    /// Several files, one to a line, each an argument of its own (a path may hold spaces).
    Files,
    /// A quantity with a unit.
    Quantity(&'static str),
    /// A whole number between two limits.
    Count(i64, i64),
    /// One of a list.
    Choice(&'static [&'static str]),
    /// A switch that is on or off at the start.
    Flag(bool),
    /// The password of the server, given to the program through its environment.
    ServerPassword,
    /// The password of a signing key, written to the standard input of the program.
    KeyPassword,
}

/// A field of a form.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arg {
    /// The option (`--axis`), or empty for a value given by its place.
    pub flag: &'static str,
    /// Its name.
    pub label: &'static Words,
    /// What it holds.
    pub kind: Kind,
    /// The command cannot run without it.
    pub required: bool,
}

/// The family of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Checks and lists of the project.
    Reports,
    /// Writing files from the project.
    Export,
    /// Sketches.
    Sketch,
    /// Files of triangles and STEP files.
    Mesh,
    /// The history of features and the drawing sheets.
    History,
    /// The project file of the suite.
    Suite,
    /// The server.
    Server,
    /// Calculators and the rest.
    Utilities,
}

impl Group {
    /// Every family, in order.
    pub const ALL: [Group; 8] = [
        Group::Reports,
        Group::Export,
        Group::Sketch,
        Group::Mesh,
        Group::History,
        Group::Suite,
        Group::Server,
        Group::Utilities,
    ];

    /// Its name.
    pub fn words(self) -> &'static Words {
        match self {
            Group::Reports => &[
                "Checks and lists",
                "Comprobaciones y listas",
                "Controlli e distinte",
                "Prüfungen und Listen",
                "Contrôles et listes",
                "Verificações e listas",
                "检查与清单",
                "検査と一覧",
            ],
            Group::Export => &[
                "Write files",
                "Escribir archivos",
                "Scrivi file",
                "Dateien schreiben",
                "Écrire des fichiers",
                "Escrever ficheiros",
                "写出文件",
                "ファイル出力",
            ],
            Group::Sketch => &[
                "Sketches",
                "Croquis",
                "Schizzi",
                "Skizzen",
                "Esquisses",
                "Esboços",
                "草图",
                "スケッチ",
            ],
            Group::Mesh => &[
                "Meshes and STEP",
                "Mallas y STEP",
                "Mesh e STEP",
                "Netze und STEP",
                "Maillages et STEP",
                "Malhas e STEP",
                "网格与 STEP",
                "メッシュと STEP",
            ],
            Group::History => &[
                "History and sheets",
                "Historial y planos",
                "Cronologia e tavole",
                "Historie und Blätter",
                "Historique et plans",
                "Histórico e folhas",
                "历史与图纸",
                "履歴と図面",
            ],
            Group::Suite => &[
                "Suite project",
                "Proyecto de la suite",
                "Progetto della suite",
                "Suite-Projekt",
                "Projet de la suite",
                "Projeto da suite",
                "套件项目",
                "スイート プロジェクト",
            ],
            Group::Server => &[
                "Server",
                "Servidor",
                "Server",
                "Server",
                "Serveur",
                "Servidor",
                "服务器",
                "サーバー",
            ],
            Group::Utilities => &[
                "Utilities",
                "Utilidades",
                "Utilità",
                "Hilfsmittel",
                "Utilitaires",
                "Utilitários",
                "实用工具",
                "ユーティリティ",
            ],
        }
    }
}

/// A command of the program as the window offers it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Command {
    /// The name that tells this form from the others.
    pub id: &'static str,
    /// The command of the program.
    pub name: &'static str,
    /// The words that always follow the command.
    pub fixed: &'static [&'static str],
    /// The family.
    pub group: Group,
    /// What it is called.
    pub title: &'static Words,
    /// What it asks for.
    pub args: &'static [Arg],
    /// It takes `--lang`.
    pub lang: bool,
    /// It takes `--config`.
    pub config: bool,
}

macro_rules! words {
    ($($name:ident = [$($w:expr),+];)+) => { $(const $name: &Words = &[$($w),+];)+ };
}

words! {
    MODULEW = ["Module", "Módulo", "Modulo", "Modul", "Module", "Módulo", "模数", "モジュール"];
    TEETHW = ["Teeth", "Dientes", "Denti", "Zähne", "Dents", "Dentes", "齿数", "歯数"];
    PRESSUREW = ["Pressure angle", "Ángulo de presión", "Angolo di pressione", "Eingriffswinkel", "Angle de pression", "Ângulo de pressão", "压力角", "圧力角"];
    BOREW = ["Bore", "Taladro central", "Foro centrale", "Bohrung", "Alésage", "Furo central", "中心孔", "軸穴"];
    MATEW = ["Teeth of the mating gear", "Dientes del engranaje conjugado", "Denti della ruota coniugata", "Zähne des Gegenrads", "Dents de la roue conjuguée", "Dentes da roda conjugada", "配对齿轮齿数", "相手歯車の歯数"];
    SIDESW = ["Sides", "Lados", "Lati", "Seiten", "Côtés", "Lados", "边数", "辺の数"];
    FLATSW = ["Across the flats", "Entre caras", "Tra le facce", "Schlüsselweite", "Sur plats", "Entre faces", "对边距离", "二面幅"];
    CORNERSW = ["Across the corners", "Entre vértices", "Tra i vertici", "Eckenmaß", "Sur angles", "Entre vértices", "对角距离", "対角距離"];
    LENGTHW2 = ["Length", "Longitud", "Lunghezza", "Länge", "Longueur", "Comprimento", "长度", "長さ"];
    WIDTHW2 = ["Width", "Ancho", "Larghezza", "Breite", "Largeur", "Largura", "宽度", "幅"];
    COLUMNSW = ["Columns", "Columnas", "Colonne", "Spalten", "Colonnes", "Colunas", "列数", "列数"];
    ROWSW = ["Rows", "Filas", "Righe", "Zeilen", "Rangées", "Linhas", "行数", "行数"];
    STEPXY = ["Step X:Y", "Paso X:Y", "Passo X:Y", "Schritt X:Y", "Pas X:Y", "Passo X:Y", "步距 X:Y", "ピッチ X:Y"];
    STARTXY = ["First hole X:Y", "Primer taladro X:Y", "Primo foro X:Y", "Erste Bohrung X:Y", "Premier trou X:Y", "Primeiro furo X:Y", "首孔 X:Y", "最初の穴 X:Y"];
    LEGSW = ["Legs and angles", "Alas y ángulos", "Ali e angoli", "Schenkel und Winkel", "Ailes et angles", "Abas e ângulos", "直边与角度", "辺と角度"];
    THICKW = ["Thickness", "Espesor", "Spessore", "Dicke", "Épaisseur", "Espessura", "厚度", "板厚"];
    KFACTORW = ["K factor", "Factor K", "Fattore K", "K-Faktor", "Facteur K", "Fator K", "K 系数", "K ファクター"];
    ROUNDW = ["Round diameter", "Diámetro redondo", "Diametro tondo", "Runddurchmesser", "Diamètre rond", "Diâmetro redondo", "圆截面直径", "丸の直径"];
    RECTW = ["Rectangle W:H", "Rectángulo A:H", "Rettangolo L:A", "Rechteck B:H", "Rectangle L:H", "Retângulo L:A", "矩形 宽:高", "角 幅:高さ"];
    WALLW = ["Tube wall", "Pared del tubo", "Parete del tubo", "Wandstärke", "Paroi du tube", "Parede do tubo", "管壁厚", "肉厚"];
    PRICEW = ["Price per kg", "Precio por kg", "Prezzo al kg", "Preis pro kg", "Prix au kg", "Preço por kg", "每公斤价格", "kg 単価"];
    FILDIAW = ["Filament diameter", "Diámetro del filamento", "Diametro del filamento", "Filamentdurchmesser", "Diamètre du filament", "Diâmetro do filamento", "耗材直径", "フィラメント径"];
    OVERHANGW = ["Overhang angle", "Ángulo de voladizo", "Angolo di sbalzo", "Überhangwinkel", "Angle de porte-à-faux", "Ângulo de saliência", "悬垂角", "オーバーハング角"];
    WIREW = ["Wire diameter", "Diámetro del hilo", "Diametro del filo", "Drahtdurchmesser", "Diamètre du fil", "Diâmetro do fio", "线径", "線径"];
    OUTERW = ["Outside diameter", "Diámetro exterior", "Diametro esterno", "Außendurchmesser", "Diamètre extérieur", "Diâmetro exterior", "外径", "外径"];
    COILSW = ["Active coils", "Espiras activas", "Spire attive", "Federnde Windungen", "Spires actives", "Espiras ativas", "有效圈数", "有効巻数"];
    MODULUSW = ["Modulus (GPa)", "Módulo (GPa)", "Modulo (GPa)", "Modul (GPa)", "Module (GPa)", "Módulo (GPa)", "模量 (GPa)", "弾性係数 (GPa)"];
    TRAVELW = ["Travel", "Recorrido", "Corsa", "Federweg", "Course", "Curso", "行程", "たわみ量"];
    SUPPORTW = ["Support", "Apoyo", "Vincolo", "Lagerung", "Appui", "Apoio", "支承方式", "支持方法"];
    LOADW = ["Load (N)", "Carga (N)", "Carico (N)", "Last (N)", "Charge (N)", "Carga (N)", "载荷 (N)", "荷重 (N)"];
    PITCHW2 = ["Pitch", "Paso", "Passo", "Steigung", "Pas", "Passo", "螺距", "ピッチ"];
    DRILLW = ["Drill", "Broca", "Punta", "Bohrer", "Foret", "Broca", "钻头", "ドリル"];
    BEDW = ["Rest on the bed", "Apoyar en la cama", "Appoggia sul piatto", "Aufs Druckbett setzen", "Poser sur le plateau", "Pousar na base", "放到热床上", "ベッドに置く"];
    CENTREXYW = ["Centre in x and y", "Centrar en x e y", "Centra in x e y", "In x und y zentrieren", "Centrer en x et y", "Centrar em x e y", "在 x、y 方向居中", "x・y で中央へ"];
    DXFW = ["Drawing to write", "Dibujo a escribir", "Disegno da scrivere", "Zeichnung schreiben", "Dessin à écrire", "Desenho a escrever", "要写出的图纸", "書き出す図面"];
    HOLEW = ["Hole diameter", "Diámetro del taladro", "Diametro del foro", "Bohrungsdurchmesser", "Diamètre du trou", "Diâmetro do furo", "孔径", "穴の直径"];
    FITW = ["Fit inside X:Y:Z", "Encajar en X:Y:Z", "Adatta a X:Y:Z", "Einpassen in X:Y:Z", "Ajuster dans X:Y:Z", "Ajustar a X:Y:Z", "缩放以放入 X:Y:Z", "X:Y:Z に収める"];
    FROMUNITW = ["File is in", "El archivo está en", "Il file è in", "Datei ist in", "Le fichier est en", "O ficheiro está em", "文件单位", "ファイルの単位"];
    PROJECT = ["Project", "Proyecto", "Progetto", "Projekt", "Projet", "Projeto", "项目", "プロジェクト"];
    SKETCHF = ["Sketch or project", "Croquis o proyecto", "Schizzo o progetto", "Skizze oder Projekt", "Esquisse ou projet", "Esboço ou projeto", "草图或项目", "スケッチまたはプロジェクト"];
    FILEIN = ["File to read", "Archivo de entrada", "File da leggere", "Eingabedatei", "Fichier à lire", "Ficheiro a ler", "输入文件", "入力ファイル"];
    OUTF = ["Write to", "Escribir en", "Scrivi in", "Schreiben nach", "Écrire dans", "Escrever em", "写入到", "出力先"];
    OVER = ["Write over", "Sobrescribir", "Sovrascrivi", "Überschreiben", "Écraser", "Substituir", "覆盖", "上書き"];
    TEXTOUT = ["As readable text", "Como texto legible", "Come testo leggibile", "Als lesbarer Text", "En texte lisible", "Como texto legível", "以可读文本", "読める文章で"];
    FORMAT = ["Format", "Formato", "Formato", "Format", "Format", "Formato", "格式", "形式"];
    AXIS = ["Axis", "Eje", "Asse", "Achse", "Axe", "Eixo", "轴", "軸"];
    ANGLE = ["Angle", "Ángulo", "Angolo", "Winkel", "Angle", "Ângulo", "角度", "角度"];
    HEIGHT = ["Height", "Altura", "Altezza", "Höhe", "Hauteur", "Altura", "高度", "高さ"];
    NAME = ["Name", "Nombre", "Nome", "Name", "Nom", "Nome", "名称", "名前"];
    SKETCHN = ["Sketch name", "Nombre del croquis", "Nome dello schizzo", "Skizzenname", "Nom de l'esquisse", "Nome do esboço", "草图名称", "スケッチ名"];
    MATERIAL = ["Material", "Material", "Materiale", "Material", "Matériau", "Material", "材料", "材料"];
    DENSITY = ["Density", "Densidad", "Densità", "Dichte", "Masse volumique", "Densidade", "密度", "密度"];
    COUNT = ["Count", "Cantidad", "Numero", "Anzahl", "Nombre de copies", "Quantidade", "数量", "個数"];
    DIAMETER = ["Diameter", "Diámetro", "Diametro", "Durchmesser", "Diamètre", "Diâmetro", "直径", "直径"];
    STEPV = ["Step X:Y:Z", "Paso X:Y:Z", "Passo X:Y:Z", "Schritt X:Y:Z", "Pas X:Y:Z", "Passo X:Y:Z", "步距 X:Y:Z", "ピッチ X:Y:Z"];
    CENTER = ["Centre", "Centro", "Centro", "Mitte", "Centre", "Centro", "中心", "中心"];
    UNIT = ["Unit", "Unidad", "Unità", "Einheit", "Unité", "Unidade", "单位", "単位"];
    DECIMALS = ["Decimals", "Decimales", "Decimali", "Nachkommastellen", "Décimales", "Decimais", "小数位", "小数点以下"];
    LIMIT = ["Limit", "Límite", "Limite", "Grenze", "Limite", "Limite", "限值", "上限"];
    USER = ["User", "Usuario", "Utente", "Benutzer", "Utilisateur", "Utilizador", "用户", "ユーザー"];
    PASSWORD = ["Password", "Contraseña", "Password", "Passwort", "Mot de passe", "Palavra-passe", "密码", "パスワード"];
    COMMENT = ["Comment", "Comentario", "Commento", "Kommentar", "Commentaire", "Comentário", "备注", "コメント"];
    KEY = ["Key file", "Archivo de clave", "File della chiave", "Schlüsseldatei", "Fichier de clé", "Ficheiro da chave", "密钥文件", "鍵ファイル"];
    KINDW = ["Kind", "Tipo", "Tipo", "Art", "Type", "Tipo", "类型", "種類"];
    TITLEW = ["Title", "Título", "Titolo", "Titel", "Titre", "Título", "标题", "タイトル"];
    DESCRIPTION = ["Description", "Descripción", "Descrizione", "Beschreibung", "Description", "Descrição", "说明", "説明"];
    CLEARANCE = ["Clearance", "Holgura", "Gioco", "Spiel", "Jeu", "Folga", "间隙", "すきま"];
    GAP = ["Gap", "Separación", "Distanza", "Abstand", "Écart", "Afastamento", "间距", "間隔"];
    SHEETW = ["Sheet width", "Ancho de la plancha", "Larghezza del foglio", "Plattenbreite", "Largeur de la plaque", "Largura da chapa", "板宽", "板の幅"];
    ELEMENTS = ["Elements", "Elementos", "Elementi", "Elemente", "Éléments", "Elementos", "元素", "要素"];
    POINTS = ["Points", "Puntos", "Punti", "Punkte", "Points", "Pontos", "点", "点"];
    FACEA = ["From face", "Desde la cara", "Dalla faccia", "Von Fläche", "De la face", "Da face", "起始面", "始点の面"];
    FACEB = ["To face", "Hasta la cara", "Alla faccia", "Bis Fläche", "À la face", "Até à face", "目标面", "終点の面"];
    VARIABLE = ["Variable", "Variable", "Variabile", "Variable", "Variable", "Variável", "变量", "変数"];
    SELECTOR = ["Selector", "Selector", "Selettore", "Auswahl", "Sélecteur", "Seletor", "选择器", "セレクター"];
    PERCENT = ["Percent", "Porcentaje", "Percentuale", "Prozent", "Pourcentage", "Percentagem", "百分比", "パーセント"];
    GROUPBY = ["Group by", "Agrupar por", "Raggruppa per", "Gruppieren nach", "Grouper par", "Agrupar por", "分组依据", "まとめ方"];
    SECOND = ["Second file", "Segundo archivo", "Secondo file", "Zweite Datei", "Second fichier", "Segundo ficheiro", "第二个文件", "2番目のファイル"];
    PATHF = ["Path sketch", "Croquis del recorrido", "Schizzo del percorso", "Pfadskizze", "Esquisse du chemin", "Esboço do percurso", "路径草图", "経路のスケッチ"];
    BYASSEMBLY = ["By assembly", "Por conjunto", "Per assieme", "Nach Baugruppe", "Par assemblage", "Por conjunto", "按装配体", "アセンブリ別"];
    DRILLSNEEDED = ["Drills and cutters needed", "Brocas y fresas necesarias", "Punte e frese necessarie", "Benötigte Bohrer und Fräser", "Forets et fraises nécessaires", "Brocas e fresas necessárias", "所需钻头和铣刀", "必要なドリルとカッター"];
    VARVALUE = ["Value of the variable", "Valor de la variable", "Valore della variabile", "Wert der Variable", "Valeur de la variable", "Valor da variável", "变量值", "変数の値"];
    CHECKVARIANTS = ["Check every variant", "Comprobar cada variante", "Controlla ogni variante", "Jede Variante prüfen", "Vérifier chaque variante", "Verificar cada variante", "检查每个变体", "全バリエーションを検査"];
    FIGURES = ["Sizes and volume", "Medidas y volumen", "Misure e volume", "Maße und Volumen", "Dimensions et volume", "Medidas e volume", "尺寸与体积", "寸法と体積"];
    GRID = ["Table for a spreadsheet", "Tabla para hoja de cálculo", "Tabella per foglio di calcolo", "Tabelle für Kalkulation", "Tableau pour tableur", "Tabela para folha de cálculo", "电子表格用表", "表計算用の表"];
    LISTSTEPS = ["List the steps", "Listar los pasos", "Elenca i passi", "Schritte auflisten", "Lister les étapes", "Listar os passos", "列出步骤", "手順を一覧表示"];
    STEPSTATE = ["State of the step", "Estado del paso", "Stato del passo", "Zustand des Schritts", "État de l'étape", "Estado do passo", "步骤状态", "手順の状態"];
    VIEWW = ["View", "Vista", "Vista", "Ansicht", "Vue", "Vista", "视图", "ビュー"];
    ASCIIW = ["ASCII text file", "Archivo de texto ASCII", "File di testo ASCII", "ASCII-Textdatei", "Fichier texte ASCII", "Ficheiro de texto ASCII", "ASCII 文本文件", "ASCII テキスト形式"];
    CUTLINE = ["Section line", "Línea de corte", "Linea di sezione", "Schnittlinie", "Trait de coupe", "Linha de corte", "剖切线", "切断線"];
    CUTAT = ["Cut position", "Posición del corte", "Posizione del taglio", "Schnittposition", "Position de la coupe", "Posição do corte", "剖切位置", "切断位置"];
    CLEARUNITS = ["Remove the project units", "Quitar las unidades del proyecto", "Rimuovi le unità del progetto", "Projekteinheiten entfernen", "Retirer les unités du projet", "Remover as unidades do projeto", "清除项目单位", "プロジェクトの単位を削除"];
    BOXFACE = ["Face of the box", "Cara de la caja", "Faccia della scatola", "Fläche des Gehäuses", "Face du boîtier", "Face da caixa", "盒体面", "箱の面"];
    LISTLAYERS = ["Only list the layers", "Solo listar las capas", "Elenca solo i livelli", "Nur Layer auflisten", "Lister seulement les calques", "Apenas listar as camadas", "仅列出图层", "レイヤー一覧のみ"];
    STARTPOINT = ["Start point", "Punto inicial", "Punto iniziale", "Startpunkt", "Point de départ", "Ponto inicial", "起点", "始点"];
    COLORSW = ["Keep the colours", "Conservar los colores", "Mantieni i colori", "Farben behalten", "Conserver les couleurs", "Manter as cores", "保留颜色", "色を保持"];
    STEPSCHEMA = ["STEP schema", "Esquema STEP", "Schema STEP", "STEP-Schema", "Schéma STEP", "Esquema STEP", "STEP 架构", "STEP スキーマ"];
    SCALEFACTOR = ["Scale factor", "Factor de escala", "Fattore di scala", "Skalierungsfaktor", "Facteur d'échelle", "Fator de escala", "缩放系数", "拡大縮小の倍率"];
    MOVEBY = ["Move by X:Y:Z", "Desplazar X:Y:Z", "Sposta di X:Y:Z", "Verschieben um X:Y:Z", "Déplacer de X:Y:Z", "Deslocar X:Y:Z", "平移 X:Y:Z", "移動量 X:Y:Z"];
    ASCSV = ["As CSV values", "Como valores CSV", "Come valori CSV", "Als CSV-Werte", "En valeurs CSV", "Como valores CSV", "以 CSV 输出", "CSV 形式"];
    KEEPSIDE = ["Side to keep", "Lado que se conserva", "Lato da tenere", "Zu behaltende Seite", "Côté à conserver", "Lado a manter", "保留侧", "残す側"];
    SECTIONPLANE = ["Section plane", "Plano de corte", "Piano di sezione", "Schnittebene", "Plan de coupe", "Plano de corte", "剖切平面", "切断面"];
    CREATEVIEWS = ["Create the views if missing", "Crear las vistas si faltan", "Crea le viste mancanti", "Fehlende Ansichten anlegen", "Créer les vues manquantes", "Criar as vistas em falta", "缺少时创建视图", "ビューがなければ作成"];
    PORTRAIT = ["Portrait sheet", "Hoja vertical", "Foglio verticale", "Hochformat", "Feuille en portrait", "Folha vertical", "纵向图纸", "縦向きの用紙"];
    DRAWSCALE = ["Drawing scale", "Escala del plano", "Scala del disegno", "Zeichnungsmaßstab", "Échelle du dessin", "Escala do desenho", "图纸比例", "図面の尺度"];
    FORCEW = ["Write even if the check fails", "Escribir aunque falle la comprobación", "Scrivi anche se il controllo fallisce", "Trotz Prüffehler schreiben", "Écrire malgré l'échec du contrôle", "Escrever mesmo se a verificação falhar", "检查未通过也写出", "検査に失敗しても出力"];
    BACKUPW = ["Keep a backup copy", "Guardar copia de seguridad", "Tieni una copia di sicurezza", "Sicherungskopie behalten", "Garder une copie de sauvegarde", "Guardar cópia de segurança", "保留备份副本", "バックアップを残す"];
    FEATLIST = ["List the steps", "Listar los pasos", "Elenca i passi", "Schritte auflisten", "Lister les étapes", "Listar os passos", "列出步骤", "手順を一覧表示"];
    FEATFILE = ["Sketch file to put in", "Croquis que añadir", "Schizzo da inserire", "Einzufügende Skizze", "Esquisse à ajouter", "Esboço a juntar", "要加入的草图文件", "追加するスケッチ"];
    FEATEXTRUDE = ["Extrude by", "Extruir", "Estrudi di", "Extrudieren um", "Extruder de", "Extrudir", "拉伸高度", "押し出し高さ"];
    FEATPOCKET = ["Pocket depth (or through)", "Fondo del vaciado (o through)", "Profondità della tasca (o through)", "Taschentiefe (oder through)", "Profondeur de la poche (ou through)", "Profundidade da cavidade (ou through)", "切除深度（或 through）", "ポケット深さ（または through）"];
    FEATSKETCH = ["Sketch", "Croquis", "Schizzo", "Skizze", "Esquisse", "Esboço", "草图", "スケッチ"];
    FEATONLY = ["Only these outlines (e1,e4)", "Solo estos contornos (e1,e4)", "Solo questi contorni (e1,e4)", "Nur diese Konturen (e1,e4)", "Seuls ces contours (e1,e4)", "Apenas estes contornos (e1,e4)", "仅这些轮廓 (e1,e4)", "この輪郭のみ (e1,e4)"];
    FEATNAME = ["Name of the step", "Nombre del paso", "Nome del passo", "Name des Schritts", "Nom de l'étape", "Nome do passo", "步骤名称", "手順の名前"];
    FEATREMOVE = ["Remove step number", "Quitar el paso número", "Rimuovi il passo numero", "Schritt Nummer entfernen", "Retirer l'étape numéro", "Remover o passo número", "删除步骤编号", "削除する手順番号"];
    APPLYBOX = ["Write into the box", "Escribir en la caja", "Scrivi nella scatola", "Ins Gehäuse übernehmen", "Écrire dans le boîtier", "Escrever na caixa", "写入盒体", "箱に反映"];
    WHOLEPROJECT = ["Sign the whole project", "Firmar todo el proyecto", "Firma l'intero progetto", "Gesamtes Projekt signieren", "Signer tout le projet", "Assinar todo o projeto", "签名整个项目", "プロジェクト全体に署名"];
    REPLACESIG = ["Replace another key's signature", "Sustituir la firma de otra clave", "Sostituisci la firma di un'altra chiave", "Fremde Signatur ersetzen", "Remplacer la signature d'une autre clé", "Substituir a assinatura de outra chave", "替换其他密钥的签名", "他の鍵の署名を置き換え"];
    METRICS = ["Link statistics", "Estadísticas del enlace", "Statistiche del collegamento", "Verbindungsstatistik", "Statistiques de la liaison", "Estatísticas da ligação", "连接统计", "通信の統計"];
    QUANTITYIN = ["Length or angle", "Longitud o ángulo", "Lunghezza o angolo", "Länge oder Winkel", "Longueur ou angle", "Comprimento ou ângulo", "长度或角度", "長さまたは角度"];
    FRACTION = ["Inch fraction (1/N)", "Fracción de pulgada (1/N)", "Frazione di pollice (1/N)", "Zollbruch (1/N)", "Fraction de pouce (1/N)", "Fração de polegada (1/N)", "英寸分数 (1/N)", "インチ分数 (1/N)"];
    OPERATIONW = ["Operation", "Operación", "Operazione", "Operation", "Opération", "Operação", "运算", "演算"];
    EDGEW = ["Edge X:Y:Z..X:Y:Z", "Arista X:Y:Z..X:Y:Z", "Spigolo X:Y:Z..X:Y:Z", "Kante X:Y:Z..X:Y:Z", "Arête X:Y:Z..X:Y:Z", "Aresta X:Y:Z..X:Y:Z", "边 X:Y:Z..X:Y:Z", "エッジ X:Y:Z..X:Y:Z"];
    CENTREW = ["Centre of the circle X:Y:Z", "Centro del círculo X:Y:Z", "Centro del cerchio X:Y:Z", "Mittelpunkt des Kreises X:Y:Z", "Centre du cercle X:Y:Z", "Centro do círculo X:Y:Z", "圆心 X:Y:Z", "円の中心 X:Y:Z"];
    CIRCLEW = ["Radius of the circle", "Radio del círculo", "Raggio del cerchio", "Kreisradius", "Rayon du cercle", "Raio do círculo", "圆的半径", "円の半径"];
    RIMAXISW = ["Axis of the circle", "Eje del círculo", "Asse del cerchio", "Achse des Kreises", "Axe du cercle", "Eixo do círculo", "圆的轴", "円の軸"];
    EMNW = ["Board file (IDF)", "Archivo de placa (IDF)", "File di scheda (IDF)", "Platinendatei (IDF)", "Fichier de carte (IDF)", "Ficheiro de placa (IDF)", "电路板文件 (IDF)", "基板ファイル (IDF)"];
    EMPW = ["Library file (IDF)", "Archivo de biblioteca (IDF)", "File di libreria (IDF)", "Bibliotheksdatei (IDF)", "Fichier de bibliothèque (IDF)", "Ficheiro de biblioteca (IDF)", "库文件 (IDF)", "ライブラリファイル (IDF)"];
    SUITEBOARDW = ["Board of the suite", "Placa de la suite", "Scheda della suite", "Platine der Suite", "Carte de la suite", "Placa da suite", "套件电路板", "スイートの基板"];
    IDFHOLESW = ["Holes to take", "Taladros que se toman", "Fori da prendere", "Zu lesende Bohrungen", "Perçages à prendre", "Furos a usar", "要读取的孔", "読み込む穴"];
    IDFBOXW = ["Also write the box to", "Escribir además la caja en", "Scrivi anche la scatola in", "Gehäuse auch schreiben nach", "Écrire aussi le boîtier dans", "Escrever também a caixa em", "同时将盒体写入", "箱も書き出す先"];
    IDFDRAWW = ["Also write the outlines as DXF to", "Escribir además los contornos en DXF en", "Scrivi anche i contorni in DXF in", "Umrisse auch als DXF schreiben nach", "Écrire aussi les contours en DXF dans", "Escrever também os contornos em DXF em", "同时将轮廓写为 DXF 到", "外形を DXF でも書き出す先"];
    PULLAXISW = ["Pull axis", "Eje de desmoldeo", "Asse di estrazione", "Entformungsachse", "Axe de démoulage", "Eixo de desmoldagem", "出模轴", "ドラフトの軸"];
    NEUTRALW = ["Neutral plane at", "Plano neutro en", "Piano neutro a", "Neutrale Ebene bei", "Plan neutre à", "Plano neutro em", "中性面位置", "中立面の位置"];
    DRAFTANGLEW = ["Angle in degrees", "Ángulo en grados", "Angolo in gradi", "Winkel in Grad", "Angle en degrés", "Ângulo em graus", "角度（度）", "角度（度）"];
    RADIUSW = ["Radius", "Radio", "Raggio", "Radius", "Rayon", "Raio", "半径", "半径"];
    SEGMENTSW = ["Segments", "Segmentos", "Segmenti", "Segmente", "Segments", "Segmentos", "分段数", "分割数"];
    PITCHW = ["Pitch", "Paso", "Passo", "Steigung", "Pas", "Passo", "螺距", "ピッチ"];
    LENGTHW = ["Length", "Longitud", "Lunghezza", "Länge", "Longueur", "Comprimento", "长度", "長さ"];
    SEMIAW = ["First semi axis", "Primer semieje", "Primo semiasse", "Erste Halbachse", "Premier demi-axe", "Primeiro semieixo", "第一半轴", "第 1 半軸"];
    SEMIBW = ["Second semi axis", "Segundo semieje", "Secondo semiasse", "Zweite Halbachse", "Second demi-axe", "Segundo semieixo", "第二半轴", "第 2 半軸"];
    TOLERANCEW = ["Tolerance of the chords", "Tolerancia de las cuerdas", "Tolleranza delle corde", "Sehnentoleranz", "Tolérance des cordes", "Tolerância das cordas", "弦公差", "弦の公差"];
    POINTSXY = ["Points X:Y,X:Y,...", "Puntos X:Y,X:Y,...", "Punti X:Y,X:Y,...", "Punkte X:Y,X:Y,...", "Points X:Y,X:Y,...", "Pontos X:Y,X:Y,...", "点 X:Y,X:Y,...", "点 X:Y,X:Y,..."];
    CLOSEDW = ["Closed curve", "Curva cerrada", "Curva chiusa", "Geschlossene Kurve", "Courbe fermée", "Curva fechada", "闭合曲线", "閉じた曲線"];
    LINKSW = ["Links, as +50:0.1 or -20:H7", "Eslabones, como +50:0.1 o -20:H7", "Anelli, come +50:0.1 o -20:H7", "Glieder, z. B. +50:0.1 oder -20:H7", "Maillons, comme +50:0.1 ou -20:H7", "Elos, como +50:0.1 ou -20:H7", "环节，如 +50:0.1 或 -20:H7", "要素（例 +50:0.1、-20:H7）"];
    PLANESW = ["Planes POSITION@FROM,...", "Planos POSICIÓN@DESDE,...", "Piani POSIZIONE@DA,...", "Ebenen POSITION@AB,...", "Plans POSITION@DE,...", "Planos POSIÇÃO@DESDE,...", "平面 位置@起点,...", "平面 位置@開始,..."];
    ROUGHAT = ["Roughness symbol at X:Y", "Símbolo de rugosidad en X:Y", "Simbolo di rugosità in X:Y", "Rauheitszeichen bei X:Y", "Symbole de rugosité en X:Y", "Símbolo de rugosidade em X:Y", "X:Y 处的粗糙度符号", "X:Y の粗さ記号"];
    MACHININGW = ["Material removal", "Arranque de material", "Asportazione di materiale", "Materialabtrag", "Enlèvement de matière", "Remoção de material", "材料去除", "除去加工"];
    TEXTW = ["Text", "Texto", "Testo", "Text", "Texte", "Texto", "文字", "文字"];
    WELDTIP = ["Weld arrow tip X:Y", "Punta de la flecha de soldadura X:Y", "Punta della freccia di saldatura X:Y", "Pfeilspitze der Schweißnaht X:Y", "Pointe de la flèche de soudure X:Y", "Ponta da seta da soldadura X:Y", "焊接箭头端点 X:Y", "溶接の矢の先 X:Y"];
    WELDFROM = ["Reference line from X:Y", "Línea de referencia desde X:Y", "Linea di riferimento da X:Y", "Bezugslinie ab X:Y", "Ligne de référence depuis X:Y", "Linha de referência desde X:Y", "基准线起点 X:Y", "基準線の始点 X:Y"];
    HIDELAYERS = ["Layers left out (A,B)", "Capas que se omiten (A,B)", "Livelli esclusi (A,B)", "Ausgelassene Ebenen (A,B)", "Calques omis (A,B)", "Camadas omitidas (A,B)", "忽略的图层 (A,B)", "除外するレイヤー (A,B)"];
    ONLYLAYERS = ["Only these layers (A,B)", "Solo estas capas (A,B)", "Solo questi livelli (A,B)", "Nur diese Ebenen (A,B)", "Seulement ces calques (A,B)", "Apenas estas camadas (A,B)", "仅这些图层 (A,B)", "このレイヤーのみ (A,B)"];
    ONEVIEW = ["One view in true size (name)", "Una vista a tamaño real (nombre)", "Una vista in scala reale (nome)", "Eine Ansicht in wahrer Größe (Name)", "Une vue en vraie grandeur (nom)", "Uma vista em tamanho real (nome)", "单个视图按实际尺寸（名称）", "1つの図を実寸で（名前）"];
    BOTHSIDES = ["Both sides", "Ambos lados", "Entrambi i lati", "Beide Seiten", "Les deux côtés", "Ambos os lados", "两侧", "表裏"];
    CONTOURW = ["Weld contour", "Contorno de la soldadura", "Profilo della saldatura", "Nahtoberfläche", "Profil de la soudure", "Contorno da soldadura", "焊缝表面形状", "溶接表面形状"];
    TAILW = ["Tail text", "Texto de la cola", "Testo della coda", "Text in der Gabel", "Texte de la queue", "Texto da cauda", "末端文字", "テールの文字"];
    LAYW = ["Surface lay", "Dirección de las huellas", "Orientamento dei solchi", "Rillenrichtung", "Orientation des stries", "Orientação das estrias", "表面纹理方向", "筋目方向"];
    ALLOWANCEW = ["Machining allowance", "Sobremedida de mecanizado", "Sovrametallo di lavorazione", "Bearbeitungszugabe", "Surépaisseur d'usinage", "Sobremetal de maquinagem", "加工余量", "削り代"];
    MINGAPW = ["Smallest gap required (mm)", "Holgura mínima exigida (mm)", "Gioco minimo richiesto (mm)", "Geforderter Mindestspalt (mm)", "Jeu minimal exigé (mm)", "Folga mínima exigida (mm)", "要求最小间隙 (mm)", "要求最小隙間 (mm)"];
    MAXGAPW = ["Largest gap required (mm)", "Holgura máxima exigida (mm)", "Gioco massimo richiesto (mm)", "Geforderter Höchstspalt (mm)", "Jeu maximal exigé (mm)", "Folga máxima exigida (mm)", "要求最大间隙 (mm)", "要求最大隙間 (mm)"];
    SIZEW = ["Size", "Tamaño", "Dimensione", "Größe", "Taille", "Tamanho", "尺寸", "サイズ"];
    OTHERSIDE = ["Sign on the other side", "Signo en el otro lado", "Segno sull'altro lato", "Zeichen auf der anderen Seite", "Signe de l'autre côté", "Sinal do outro lado", "符号在另一侧", "反対側に記号"];
    ALLAROUND = ["All round", "Todo alrededor", "Tutto intorno", "Ringsum", "Sur tout le pourtour", "Em todo o redor", "环绕", "全周"];
    FIELDW = ["Made on the site", "Hecha en obra", "Eseguita in cantiere", "Baustellenschweißung", "Faite sur chantier", "Feita em obra", "现场焊接", "現場溶接"];
    SCRIPTF = ["Script file", "Archivo del guion", "File dello script", "Skriptdatei", "Fichier du script", "Ficheiro do guião", "脚本文件", "スクリプトファイル"];
    TEXTH = ["Text height", "Altura del texto", "Altezza del testo", "Texthöhe", "Hauteur du texte", "Altura do texto", "文字高度", "文字の高さ"];
}

const fn arg(flag: &'static str, label: &'static Words, kind: Kind) -> Arg {
    Arg {
        flag,
        label,
        kind,
        required: false,
    }
}

const fn need(flag: &'static str, label: &'static Words, kind: Kind) -> Arg {
    Arg {
        flag,
        label,
        kind,
        required: true,
    }
}

const PROJ: Arg = need("", PROJECT, Kind::File("phoenixproj"));
const SKP: Arg = need("", SKETCHF, Kind::File("phoenixsketch"));
const SUITEF: Arg = need("", FILEIN, Kind::File("eh3d"));
const MESHIN: Arg = need("", FILEIN, Kind::File("stl"));
const TEXT_ON: Arg = arg("--text", TEXTOUT, Kind::Flag(true));
const OUT: Arg = arg("--out", OUTF, Kind::Out);
const MESHOUT: Arg = need("", OUTF, Kind::Out);
const OVERW: Arg = arg("--overwrite", OVER, Kind::Flag(false));
const USERA: Arg = arg("--user", USER, Kind::Text);
const PASS: Arg = arg("", PASSWORD, Kind::ServerPassword);
const KEYPASS: Arg = arg("--password-stdin", PASSWORD, Kind::KeyPassword);
const AXES: &[&str] = &["x", "y", "z"];
const FLAT: &[&str] = &["dxf", "svg", "step"];
const LENGTH_UNITS: &[&str] = &["", "nm", "um", "mm", "cm", "m", "in", "mil"];

macro_rules! command {
    ($id:expr, $name:expr, $fixed:expr, $group:ident, $lang:expr, $config:expr, [$($w:expr),+], [$($a:expr),* $(,)?]) => {
        Command {
            id: $id,
            name: $name,
            fixed: &$fixed,
            group: Group::$group,
            title: &[$($w),+],
            args: &[$($a),*],
            lang: $lang,
            config: $config,
        }
    };
}

/// Every command the window offers: all of the program but the window itself.
pub const COMMANDS: &[Command] = &[
    command!(
        "check",
        "check",
        [],
        Reports,
        true,
        true,
        [
            "Check the project",
            "Comprobar el proyecto",
            "Controlla il progetto",
            "Projekt prüfen",
            "Vérifier le projet",
            "Verificar o projeto",
            "检查项目",
            "プロジェクトを検査"
        ],
        [PROJ]
    ),
    command!(
        "interference",
        "interference",
        [],
        Reports,
        true,
        true,
        [
            "Interference between parts",
            "Interferencias entre piezas",
            "Interferenze tra parti",
            "Durchdringungen der Teile",
            "Interférences entre pièces",
            "Interferências entre peças",
            "零件干涉",
            "部品の干渉"
        ],
        [PROJ]
    ),
    command!(
        "clearance",
        "clearance",
        [],
        Reports,
        true,
        true,
        [
            "Parts that are too close",
            "Piezas demasiado juntas",
            "Parti troppo vicine",
            "Zu nahe Teile",
            "Pièces trop proches",
            "Peças demasiado próximas",
            "过近的零件",
            "近すぎる部品"
        ],
        [PROJ, TEXT_ON]
    ),
    command!(
        "compare",
        "compare",
        [],
        Reports,
        true,
        true,
        [
            "Compare two versions",
            "Comparar dos versiones",
            "Confronta due versioni",
            "Zwei Stände vergleichen",
            "Comparer deux versions",
            "Comparar duas versões",
            "比较两个版本",
            "2つの版を比較"
        ],
        [PROJ, need("", SECOND, Kind::File("")), TEXT_ON]
    ),
    command!(
        "bill",
        "bill",
        [],
        Reports,
        false,
        true,
        [
            "Bill of materials (parts)",
            "Lista de piezas y cortes",
            "Distinta dei pezzi",
            "Stückliste der Teile",
            "Liste des pièces et coupes",
            "Lista de peças e cortes",
            "零件下料单",
            "部品表"
        ],
        [PROJ]
    ),
    command!(
        "bom",
        "bom",
        [],
        Reports,
        true,
        true,
        [
            "Bill of materials with cost",
            "Lista de materiales con coste",
            "Distinta con costi",
            "Stückliste mit Kosten",
            "Nomenclature chiffrée",
            "Lista de materiais com custo",
            "带成本的物料清单",
            "原価付き部品表"
        ],
        [
            PROJ,
            TEXT_ON,
            arg(
                "--group",
                GROUPBY,
                Kind::Choice(&["", "material", "kind", "name"])
            ),
            arg("--by-assembly", BYASSEMBLY, Kind::Flag(false))
        ]
    ),
    command!(
        "bom-costs",
        "bom-costs",
        [],
        Reports,
        true,
        true,
        [
            "Where the cost goes",
            "En qué se va el coste",
            "Dove va il costo",
            "Wohin die Kosten gehen",
            "Répartition des coûts",
            "Onde vai o custo",
            "成本构成",
            "原価の内訳"
        ],
        [
            PROJ,
            arg("--tax", PERCENT, Kind::Quantity("")),
            arg("--top", COUNT, Kind::Count(0, 1000)),
            TEXT_ON
        ]
    ),
    command!(
        "partlist",
        "partlist",
        [],
        Reports,
        true,
        true,
        [
            "List of the placed parts",
            "Lista de piezas colocadas",
            "Elenco delle parti",
            "Liste der Teile",
            "Liste des pièces posées",
            "Lista das peças colocadas",
            "已放置零件清单",
            "配置部品の一覧"
        ],
        [PROJ, TEXT_ON]
    ),
    command!(
        "cutplan",
        "cutplan",
        [],
        Reports,
        true,
        true,
        [
            "Cutting plan of the profiles",
            "Plan de corte de perfiles",
            "Piano di taglio",
            "Zuschnittplan",
            "Plan de débit",
            "Plano de corte",
            "型材下料方案",
            "切断計画"
        ],
        [PROJ, TEXT_ON]
    ),
    command!(
        "holes",
        "holes",
        [],
        Reports,
        true,
        true,
        [
            "Schedule of holes",
            "Tabla de taladros",
            "Tabella dei fori",
            "Bohrungstabelle",
            "Tableau des perçages",
            "Tabela de furos",
            "孔位表",
            "穴あけ表"
        ],
        [
            PROJ,
            arg("--tools", DRILLSNEEDED, Kind::Flag(false)),
            TEXT_ON
        ]
    ),
    command!(
        "placements",
        "placements",
        [],
        Reports,
        true,
        true,
        [
            "Places of the parts",
            "Colocaciones y despiece",
            "Posizioni delle parti",
            "Lage der Teile",
            "Positions des pièces",
            "Posições das peças",
            "零件位置",
            "部品の配置"
        ],
        [
            PROJ,
            arg("--explode", PERCENT, Kind::Count(0, 500)),
            TEXT_ON
        ]
    ),
    command!(
        "balance",
        "balance",
        [],
        Reports,
        true,
        true,
        [
            "Mass and centre of mass",
            "Masa y centro de masas",
            "Massa e baricentro",
            "Masse und Schwerpunkt",
            "Masse et centre de gravité",
            "Massa e centro de massa",
            "质量与质心",
            "質量と重心"
        ],
        [PROJ]
    ),
    command!(
        "faces",
        "faces",
        [],
        Reports,
        true,
        true,
        [
            "Measure between faces",
            "Medir entre caras",
            "Misura tra facce",
            "Zwischen Flächen messen",
            "Mesurer entre faces",
            "Medir entre faces",
            "面间测量",
            "面の間を測定"
        ],
        [
            PROJ,
            need(
                "--from",
                FACEA,
                Kind::Choice(&["front", "back", "left", "right", "top", "bottom"])
            ),
            need(
                "--to",
                FACEB,
                Kind::Choice(&["back", "front", "right", "left", "bottom", "top"])
            )
        ]
    ),
    command!(
        "select",
        "select",
        [],
        Reports,
        true,
        false,
        [
            "Names picked by a selector",
            "Nombres que elige un selector",
            "Nomi scelti da un selettore",
            "Namen einer Auswahl",
            "Noms choisis par un sélecteur",
            "Nomes de um seletor",
            "选择器匹配的名称",
            "セレクターで選ぶ名前"
        ],
        [PROJ, need("", SELECTOR, Kind::Text)]
    ),
    command!(
        "params",
        "params",
        [],
        Reports,
        true,
        false,
        [
            "Parameters and limits",
            "Parámetros y límites",
            "Parametri e limiti",
            "Parameter und Grenzen",
            "Paramètres et limites",
            "Parâmetros e limites",
            "参数与限值",
            "パラメータと限界"
        ],
        [PROJ, arg("--limits", LIMIT, Kind::File("")), TEXT_ON]
    ),
    command!(
        "variables",
        "variables",
        [],
        Reports,
        true,
        false,
        [
            "List the variables",
            "Listar las variables",
            "Elenca le variabili",
            "Variablen auflisten",
            "Lister les variables",
            "Listar as variáveis",
            "列出变量",
            "変数の一覧"
        ],
        [PROJ, TEXT_ON]
    ),
    command!(
        "variables-add",
        "variables",
        [],
        Reports,
        true,
        false,
        [
            "Add a variable",
            "Añadir una variable",
            "Aggiungi una variabile",
            "Variable hinzufügen",
            "Ajouter une variable",
            "Adicionar uma variável",
            "添加变量",
            "変数を追加"
        ],
        [
            PROJ,
            need("--add", NAME, Kind::Text),
            need("--value", VARVALUE, Kind::Text),
            arg(
                "--kind",
                KINDW,
                Kind::Choice(&["length", "number", "angle"])
            )
        ]
    ),
    command!(
        "variables-set",
        "variables",
        [],
        Reports,
        true,
        false,
        [
            "Change a variable",
            "Cambiar una variable",
            "Cambia una variabile",
            "Variable ändern",
            "Modifier une variable",
            "Alterar uma variável",
            "修改变量",
            "変数を変更"
        ],
        [
            PROJ,
            need("--set", NAME, Kind::Text),
            need("--value", VARVALUE, Kind::Text)
        ]
    ),
    command!(
        "variables-follow",
        "variables",
        [],
        Reports,
        true,
        false,
        [
            "Variable that follows a dimension",
            "Variable que sigue una cota",
            "Variabile che segue una quota",
            "Variable folgt einem Maß",
            "Variable liée à une cote",
            "Variável que segue uma cota",
            "跟随尺寸的变量",
            "寸法に追従する変数"
        ],
        [
            PROJ,
            need("--follow", NAME, Kind::Text),
            need("--sketch", SKETCHN, Kind::Text),
            need("--constraint", ELEMENTS, Kind::Text)
        ]
    ),
    command!(
        "variables-stop",
        "variables",
        [],
        Reports,
        true,
        false,
        [
            "Stop following",
            "Dejar de seguir",
            "Smetti di seguire",
            "Nicht mehr folgen",
            "Cesser de suivre",
            "Deixar de seguir",
            "停止跟随",
            "追従を解除"
        ],
        [PROJ, need("--stop", NAME, Kind::Text)]
    ),
    command!(
        "variants",
        "variants",
        [],
        Reports,
        true,
        false,
        [
            "List the variants",
            "Listar las variantes",
            "Elenca le varianti",
            "Varianten auflisten",
            "Lister les variantes",
            "Listar as variantes",
            "列出变型",
            "バリエーション一覧"
        ],
        [
            PROJ,
            arg("--check", CHECKVARIANTS, Kind::Flag(false)),
            arg("--figures", FIGURES, Kind::Flag(false)),
            arg("--grid", GRID, Kind::Flag(false)),
            arg("--steps", LISTSTEPS, Kind::Flag(false)),
            TEXT_ON
        ]
    ),
    command!(
        "variants-keep",
        "variants",
        [],
        Reports,
        true,
        false,
        [
            "Keep the values as a variant",
            "Guardar como variante",
            "Salva come variante",
            "Als Variante merken",
            "Garder comme variante",
            "Guardar como variante",
            "保存为变型",
            "バリエーションとして保存"
        ],
        [
            PROJ,
            need("--keep", NAME, Kind::Text),
            arg("--only", VARIABLE, Kind::Text)
        ]
    ),
    command!(
        "variants-set",
        "variants",
        [],
        Reports,
        true,
        false,
        [
            "Change a value of a variant",
            "Cambiar un valor de variante",
            "Cambia un valore di variante",
            "Variantenwert ändern",
            "Modifier une valeur de variante",
            "Alterar um valor de variante",
            "修改变型的值",
            "バリエーションの値を変更"
        ],
        [
            PROJ,
            need("--set", NAME, Kind::Text),
            need("--variable", VARIABLE, Kind::Text),
            need("--value", VARVALUE, Kind::Text)
        ]
    ),
    command!(
        "variants-step",
        "variants",
        [],
        Reports,
        true,
        false,
        [
            "Step of a variant on or off",
            "Paso de una variante sí o no",
            "Passo di una variante",
            "Schritt einer Variante",
            "Étape d'une variante",
            "Passo de uma variante",
            "变型中的步骤开关",
            "バリエーションの工程"
        ],
        [
            PROJ,
            need("--set", NAME, Kind::Text),
            need("--step", ELEMENTS, Kind::Text),
            need("--state", STEPSTATE, Kind::Choice(&["off", "on", "keep"]))
        ]
    ),
    command!(
        "variants-apply",
        "variants",
        [],
        Reports,
        true,
        false,
        [
            "Apply a variant",
            "Aplicar una variante",
            "Applica una variante",
            "Variante anwenden",
            "Appliquer une variante",
            "Aplicar uma variante",
            "应用变型",
            "バリエーションを適用"
        ],
        [PROJ, need("--apply", NAME, Kind::Text)]
    ),
    command!(
        "variants-remove",
        "variants",
        [],
        Reports,
        true,
        false,
        [
            "Remove a variant",
            "Quitar una variante",
            "Rimuovi una variante",
            "Variante entfernen",
            "Supprimer une variante",
            "Remover uma variante",
            "删除变型",
            "バリエーションを削除"
        ],
        [PROJ, need("--remove", NAME, Kind::Text)]
    ),
    command!(
        "variants-import",
        "variants",
        [],
        Reports,
        true,
        false,
        [
            "Import a table of variants",
            "Importar tabla de variantes",
            "Importa tabella varianti",
            "Variantentabelle einlesen",
            "Importer un tableau de variantes",
            "Importar tabela de variantes",
            "导入变型表",
            "バリエーション表を読込"
        ],
        [PROJ, need("--import", FILEIN, Kind::File("csv"))]
    ),
    command!(
        "variants-export",
        "variants",
        [],
        Reports,
        true,
        false,
        [
            "Export every variant",
            "Exportar cada variante",
            "Esporta ogni variante",
            "Alle Varianten ausgeben",
            "Exporter chaque variante",
            "Exportar cada variante",
            "导出全部变型",
            "全バリエーションを出力"
        ],
        [
            PROJ,
            need("--export", OUTF, Kind::Out),
            arg("--format", FORMAT, Kind::Choice(&["stl", "step", "script"])),
            OVERW
        ]
    ),
    command!(
        "export",
        "export",
        [],
        Export,
        true,
        true,
        [
            "Export the model",
            "Exportar el modelo",
            "Esporta il modello",
            "Modell ausgeben",
            "Exporter le modèle",
            "Exportar o modelo",
            "导出模型",
            "モデルを出力"
        ],
        [
            PROJ,
            need(
                "--format",
                FORMAT,
                Kind::Choice(&[
                    "stl", "obj", "3mf", "dxf", "svg", "pdf", "step", "script", "report", "bill",
                    "order"
                ])
            ),
            arg(
                "--view",
                VIEWW,
                Kind::Choice(&["", "top", "front", "side", "sheet"])
            ),
            OUT,
            OVERW,
            arg("--ascii", ASCIIW, Kind::Flag(false)),
            arg("--title-field", TITLEW, Kind::Text),
            arg("--cut-line", CUTLINE, Kind::Text),
            arg("--force", FORCEW, Kind::Flag(false))
        ]
    ),
    command!(
        "panels",
        "panels",
        [],
        Export,
        true,
        false,
        [
            "Faces as flat panels",
            "Caras como paneles planos",
            "Facce come pannelli piani",
            "Flächen als Platten",
            "Faces en panneaux plats",
            "Faces como painéis planos",
            "展开为平板",
            "面を板材に展開"
        ],
        [
            PROJ,
            MESHOUT,
            arg("--sheet-width", SHEETW, Kind::Quantity("mm")),
            arg("--gap", GAP, Kind::Quantity("mm")),
            OVERW
        ]
    ),
    command!(
        "section",
        "section",
        [],
        Export,
        true,
        true,
        [
            "Section of the model",
            "Sección del modelo",
            "Sezione del modello",
            "Schnitt durch das Modell",
            "Coupe du modèle",
            "Secção do modelo",
            "模型剖面",
            "モデルの断面"
        ],
        [
            PROJ,
            need("--axis", AXIS, Kind::Choice(AXES)),
            need("--at", CUTAT, Kind::Quantity("mm")),
            arg("--format", FORMAT, Kind::Choice(&["", "dxf", "svg"])),
            OUT,
            OVERW
        ]
    ),
    command!(
        "new",
        "new",
        [],
        Export,
        true,
        false,
        [
            "New project from a template",
            "Proyecto nuevo desde plantilla",
            "Nuovo progetto da modello",
            "Neues Projekt aus Vorlage",
            "Nouveau projet d'après modèle",
            "Novo projeto a partir de modelo",
            "从模板新建项目",
            "テンプレートから新規作成"
        ],
        [
            need(
                "--template",
                NAME,
                Kind::Choice(&["box", "plate", "frame", "assembly"])
            ),
            need("--out", OUTF, Kind::Out),
            OVERW
        ]
    ),
    command!(
        "templates",
        "templates",
        [],
        Export,
        true,
        false,
        [
            "List the templates",
            "Listar plantillas",
            "Elenca i modelli",
            "Vorlagen auflisten",
            "Lister les modèles",
            "Listar modelos",
            "列出模板",
            "テンプレート一覧"
        ],
        []
    ),
    command!(
        "project-units",
        "project-units",
        [],
        Export,
        true,
        true,
        [
            "Units kept in the project",
            "Unidades del proyecto",
            "Unità del progetto",
            "Einheiten des Projekts",
            "Unités du projet",
            "Unidades do projeto",
            "项目单位",
            "プロジェクトの単位"
        ],
        [
            PROJ,
            arg("--unit", UNIT, Kind::Choice(LENGTH_UNITS)),
            arg("--decimals", DECIMALS, Kind::Count(0, 12)),
            arg("--clear", CLEARUNITS, Kind::Flag(false)),
            OUT,
            OVERW
        ]
    ),
    command!(
        "library",
        "library",
        [],
        Export,
        false,
        true,
        [
            "Check a library of parts",
            "Comprobar biblioteca de piezas",
            "Controlla libreria di parti",
            "Teilebibliothek prüfen",
            "Vérifier une bibliothèque",
            "Verificar biblioteca de peças",
            "检查零件库",
            "部品ライブラリを検査"
        ],
        [need("", FILEIN, Kind::File("phoenixlib"))]
    ),
    command!(
        "sketch-export",
        "sketch-export",
        [],
        Sketch,
        true,
        true,
        [
            "Export a sketch",
            "Exportar un croquis",
            "Esporta uno schizzo",
            "Skizze ausgeben",
            "Exporter une esquisse",
            "Exportar um esboço",
            "导出草图",
            "スケッチを出力"
        ],
        [
            SKP,
            need("--format", FORMAT, Kind::Choice(FLAT)),
            arg("--height", HEIGHT, Kind::Quantity("mm")),
            arg("--sketch", SKETCHN, Kind::Text),
            OUT,
            OVERW
        ]
    ),
    command!(
        "sketch-import",
        "sketch-import",
        [],
        Sketch,
        true,
        true,
        [
            "Import a DXF or SVG drawing",
            "Importar dibujo DXF o SVG",
            "Importa disegno DXF o SVG",
            "DXF- oder SVG-Zeichnung lesen",
            "Importer un dessin DXF ou SVG",
            "Importar desenho DXF ou SVG",
            "导入 DXF 或 SVG",
            "DXF・SVG を読込"
        ],
        [
            need("", FILEIN, Kind::File("dxf")),
            OUT,
            arg("--name", NAME, Kind::Text),
            arg(
                "--face",
                BOXFACE,
                Kind::Choice(&["", "front", "back", "left", "right", "top", "bottom"])
            ),
            arg(
                "--unit",
                UNIT,
                Kind::Choice(&["", "mm", "cm", "m", "in", "auto"])
            ),
            arg("--layers", ELEMENTS, Kind::Text),
            arg("--list-layers", LISTLAYERS, Kind::Flag(false)),
            OVERW
        ]
    ),
    command!(
        "revolve",
        "revolve",
        [],
        Sketch,
        true,
        true,
        [
            "Revolve a sketch",
            "Revolucionar un croquis",
            "Rivoluziona uno schizzo",
            "Skizze rotieren",
            "Révolution d'une esquisse",
            "Revolução de um esboço",
            "旋转草图",
            "スケッチを回転体に"
        ],
        [
            SKP,
            need("--axis", AXIS, Kind::Choice(&["x", "y"])),
            arg("--angle", ANGLE, Kind::Quantity("")),
            arg("--sketch", SKETCHN, Kind::Text),
            arg("--material", MATERIAL, Kind::Text),
            OUT,
            OVERW
        ]
    ),
    command!(
        "sweep",
        "sweep",
        [],
        Sketch,
        true,
        true,
        [
            "Sweep a profile along a path",
            "Barrer un perfil por un recorrido",
            "Estrudi lungo un percorso",
            "Profil entlang Pfad ziehen",
            "Balayer un profil",
            "Varrer um perfil",
            "沿路径扫掠",
            "経路に沿って掃引"
        ],
        [
            SKP,
            need("--path", PATHF, Kind::File("phoenixsketch")),
            arg("--profile-sketch", SKETCHN, Kind::Text),
            arg("--path-sketch", PATHF, Kind::Text),
            arg("--material", MATERIAL, Kind::Text),
            OUT,
            OVERW
        ]
    ),
    command!(
        "sketch-info",
        "sketch-info",
        [],
        Sketch,
        true,
        true,
        [
            "What a sketch holds",
            "Contenido de un croquis",
            "Contenuto di uno schizzo",
            "Inhalt einer Skizze",
            "Contenu d'une esquisse",
            "Conteúdo de um esboço",
            "草图内容",
            "スケッチの内容"
        ],
        [SKP]
    ),
    command!(
        "sketch-check",
        "sketch-check",
        [],
        Sketch,
        true,
        true,
        [
            "Check a sketch",
            "Comprobar un croquis",
            "Controlla uno schizzo",
            "Skizze prüfen",
            "Vérifier une esquisse",
            "Verificar um esboço",
            "检查草图",
            "スケッチを検査"
        ],
        [SKP, arg("--sketch", SKETCHN, Kind::Text), TEXT_ON]
    ),
    command!(
        "sketch-points",
        "sketch-points",
        [],
        Sketch,
        true,
        false,
        [
            "Points from typed coordinates",
            "Puntos por coordenadas",
            "Punti da coordinate",
            "Punkte aus Koordinaten",
            "Points par coordonnées",
            "Pontos por coordenadas",
            "按坐标输入点",
            "座標入力で点を置く"
        ],
        [
            need("", POINTS, Kind::Several),
            arg("--start", STARTPOINT, Kind::Text),
            TEXT_ON
        ]
    ),
    command!(
        "sketch-chamfer",
        "sketch-edit",
        ["--op", "chamfer"],
        Sketch,
        false,
        true,
        [
            "Chamfer a corner (file)",
            "Achaflanar esquina (archivo)",
            "Smussa angolo (file)",
            "Ecke fasen (Datei)",
            "Chanfreiner un coin (fichier)",
            "Chanfrar canto (ficheiro)",
            "倒角(文件)",
            "面取り(ファイル)"
        ],
        [
            SKP,
            need("--lines", ELEMENTS, Kind::Text),
            need("--distance", GAP, Kind::Quantity("mm")),
            OUT,
            OVERW
        ]
    ),
    command!(
        "sketch-trim",
        "sketch-edit",
        ["--op", "trim"],
        Sketch,
        false,
        true,
        [
            "Trim a line (file)",
            "Recortar línea (archivo)",
            "Taglia linea (file)",
            "Linie stutzen (Datei)",
            "Ajuster une ligne (fichier)",
            "Aparar linha (ficheiro)",
            "修剪直线(文件)",
            "トリム(ファイル)"
        ],
        [
            SKP,
            need("--line", ELEMENTS, Kind::Text),
            need("--cutter", ELEMENTS, Kind::Text),
            arg("--drop", ELEMENTS, Kind::Text),
            OUT,
            OVERW
        ]
    ),
    command!(
        "sketch-extend",
        "sketch-edit",
        ["--op", "extend"],
        Sketch,
        false,
        true,
        [
            "Extend a line (file)",
            "Alargar línea (archivo)",
            "Estendi linea (file)",
            "Linie verlängern (Datei)",
            "Prolonger une ligne (fichier)",
            "Prolongar linha (ficheiro)",
            "延伸直线(文件)",
            "延長(ファイル)"
        ],
        [
            SKP,
            need("--line", ELEMENTS, Kind::Text),
            need("--to", ELEMENTS, Kind::Text),
            OUT,
            OVERW
        ]
    ),
    command!(
        "sketch-linear",
        "sketch-edit",
        ["--op", "linear"],
        Sketch,
        false,
        true,
        [
            "Linear pattern (file)",
            "Patrón lineal (archivo)",
            "Serie lineare (file)",
            "Lineares Muster (Datei)",
            "Répétition linéaire (fichier)",
            "Padrão linear (ficheiro)",
            "线性阵列(文件)",
            "直線パターン(ファイル)"
        ],
        [
            SKP,
            need("--items", ELEMENTS, Kind::Text),
            need("--step", GAP, Kind::Text),
            need("--count", COUNT, Kind::Count(2, 500)),
            OUT,
            OVERW
        ]
    ),
    command!(
        "sketch-circular",
        "sketch-edit",
        ["--op", "circular"],
        Sketch,
        false,
        true,
        [
            "Circular pattern (file)",
            "Patrón circular (archivo)",
            "Serie circolare (file)",
            "Kreismuster (Datei)",
            "Répétition circulaire (fichier)",
            "Padrão circular (ficheiro)",
            "环形阵列(文件)",
            "円形パターン(ファイル)"
        ],
        [
            SKP,
            need("--items", ELEMENTS, Kind::Text),
            need("--center", CENTER, Kind::Text),
            need("--count", COUNT, Kind::Count(2, 500)),
            arg("--step", ANGLE, Kind::Quantity("")),
            OUT,
            OVERW
        ]
    ),
    command!(
        "sketch-offset",
        "sketch-edit",
        ["--op", "offset"],
        Sketch,
        false,
        true,
        [
            "Offset an outline (file)",
            "Desfase de contorno (archivo)",
            "Offset di un contorno (file)",
            "Kontur versetzen (Datei)",
            "Décaler un contour (fichier)",
            "Desviar contorno (ficheiro)",
            "轮廓偏移(文件)",
            "オフセット(ファイル)"
        ],
        [
            SKP,
            need("--items", ELEMENTS, Kind::Text),
            need("--distance", GAP, Kind::Quantity("mm")),
            OUT,
            OVERW
        ]
    ),
    command!(
        "sketch-reference",
        "sketch-edit",
        ["--op", "reference"],
        Sketch,
        false,
        true,
        [
            "Dimension as reference (file)",
            "Cota de referencia (archivo)",
            "Quota di riferimento (file)",
            "Maß als Referenz (Datei)",
            "Cote de référence (fichier)",
            "Cota de referência (ficheiro)",
            "设为参考尺寸(文件)",
            "参照寸法にする(ファイル)"
        ],
        [SKP, need("--constraint", ELEMENTS, Kind::Text), OUT, OVERW]
    ),
    command!(
        "sketch-driving",
        "sketch-edit",
        ["--op", "driving"],
        Sketch,
        false,
        true,
        [
            "Dimension that drives (file)",
            "Cota motriz (archivo)",
            "Quota guida (file)",
            "Treibendes Maß (Datei)",
            "Cote pilotante (fichier)",
            "Cota motriz (ficheiro)",
            "设为驱动尺寸(文件)",
            "駆動寸法にする(ファイル)"
        ],
        [SKP, need("--constraint", ELEMENTS, Kind::Text), OUT, OVERW]
    ),
    command!(
        "mesh-info",
        "mesh-info",
        [],
        Mesh,
        false,
        true,
        [
            "Information about a solid",
            "Información de un sólido",
            "Informazioni su un solido",
            "Angaben zu einem Körper",
            "Informations sur un solide",
            "Informações de um sólido",
            "实体信息",
            "立体の情報"
        ],
        [
            MESHIN,
            arg("--density", DENSITY, Kind::Quantity("")),
            arg("--material", MATERIAL, Kind::Text)
        ]
    ),
    command!(
        "mesh-check",
        "mesh-check",
        [],
        Mesh,
        true,
        true,
        [
            "Check and repair a mesh",
            "Comprobar y reparar malla",
            "Controlla e ripara mesh",
            "Netz prüfen und reparieren",
            "Vérifier et réparer un maillage",
            "Verificar e reparar malha",
            "检查与修复网格",
            "メッシュの検査と修復"
        ],
        [MESHIN, arg("--repair", OUTF, Kind::Out), OVERW]
    ),
    command!(
        "mesh-convert",
        "mesh-convert",
        [],
        Mesh,
        true,
        true,
        [
            "Convert a solid",
            "Convertir un sólido",
            "Converti un solido",
            "Körper umwandeln",
            "Convertir un solide",
            "Converter um sólido",
            "转换实体格式",
            "形式を変換"
        ],
        [
            MESHIN,
            MESHOUT,
            arg("--ascii", ASCIIW, Kind::Flag(false)),
            arg("--colors", COLORSW, Kind::Flag(false)),
            arg(
                "--schema",
                STEPSCHEMA,
                Kind::Choice(&["", "ap203", "ap214"])
            ),
            OVERW
        ]
    ),
    command!(
        "mesh-transform",
        "mesh-transform",
        [],
        Mesh,
        true,
        false,
        [
            "Scale, turn, mirror, move",
            "Escalar, girar, reflejar, mover",
            "Scala, ruota, specchia, sposta",
            "Skalieren, drehen, spiegeln",
            "Échelle, rotation, miroir",
            "Escalar, rodar, espelhar, mover",
            "缩放、旋转、镜像、移动",
            "拡大・回転・反転・移動"
        ],
        [
            MESHIN,
            MESHOUT,
            arg("--scale", SCALEFACTOR, Kind::Text),
            arg("--rotate", ANGLE, Kind::Text),
            arg("--about", CENTER, Kind::Text),
            arg("--mirror", AXIS, Kind::Text),
            arg("--move", MOVEBY, Kind::Text),
            arg("--colors", COLORSW, Kind::Flag(false)),
            arg(
                "--from-unit",
                FROMUNITW,
                Kind::Choice(&["", "cm", "m", "in"])
            ),
            arg("--fit", FITW, Kind::Text),
            arg("--center-xy", CENTREXYW, Kind::Flag(false)),
            arg("--on-bed", BEDW, Kind::Flag(false)),
            OVERW
        ]
    ),
    command!(
        "mesh-pattern-linear",
        "mesh-pattern",
        [],
        Mesh,
        true,
        false,
        [
            "Repeat in a line",
            "Repetir en línea",
            "Ripeti in linea",
            "In Reihe wiederholen",
            "Répéter en ligne",
            "Repetir em linha",
            "直线复制",
            "直線に複製"
        ],
        [
            MESHIN,
            MESHOUT,
            need("--linear", COUNT, Kind::Count(2, 500)),
            need("--step", STEPV, Kind::Text),
            OVERW
        ]
    ),
    command!(
        "mesh-pattern-circular",
        "mesh-pattern",
        [],
        Mesh,
        true,
        false,
        [
            "Repeat round an axis",
            "Repetir alrededor de un eje",
            "Ripeti intorno a un asse",
            "Um Achse wiederholen",
            "Répéter autour d'un axe",
            "Repetir em torno de um eixo",
            "环形复制",
            "軸まわりに複製"
        ],
        [
            MESHIN,
            MESHOUT,
            need("--circular", COUNT, Kind::Count(2, 500)),
            need("--axis", AXIS, Kind::Choice(AXES)),
            arg("--center", CENTER, Kind::Text),
            arg("--angle", ANGLE, Kind::Quantity("")),
            OVERW
        ]
    ),
    command!(
        "mesh-slice",
        "mesh-slice",
        [],
        Mesh,
        true,
        false,
        [
            "Cut a section",
            "Sacar una sección",
            "Ricava una sezione",
            "Schnitt erzeugen",
            "Tirer une coupe",
            "Obter uma secção",
            "截取剖面",
            "断面を作る"
        ],
        [
            MESHIN,
            need("--axis", AXIS, Kind::Choice(AXES)),
            need("--at", CUTAT, Kind::Quantity("mm")),
            arg("--svg", OUTF, Kind::Out),
            arg("--csv", ASCSV, Kind::Flag(false)),
            OVERW
        ]
    ),
    command!(
        "mesh-clip",
        "mesh-clip",
        [],
        Mesh,
        true,
        false,
        [
            "Clip by a plane or a box",
            "Recortar por plano o caja",
            "Taglia con piano o box",
            "Mit Ebene oder Box beschneiden",
            "Découper par plan ou boîte",
            "Recortar por plano ou caixa",
            "按平面或盒裁剪",
            "平面や箱で切り取る"
        ],
        [
            MESHIN,
            MESHOUT,
            arg("--axis", AXIS, Kind::Choice(&["", "x", "y", "z"])),
            arg("--at", CUTAT, Kind::Quantity("mm")),
            arg("--keep", KEEPSIDE, Kind::Choice(&["", "above", "below"])),
            arg("--box", LIMIT, Kind::Text),
            OVERW
        ]
    ),
    command!(
        "history-check",
        "history-check",
        [],
        History,
        true,
        true,
        [
            "Check the history of features",
            "Comprobar el historial",
            "Controlla la cronologia",
            "Historie prüfen",
            "Vérifier l'historique",
            "Verificar o histórico",
            "检查特征历史",
            "フィーチャー履歴を検査"
        ],
        [
            PROJ,
            TEXT_ON,
            arg("--glb", OUTF, Kind::Out),
            arg("--stl", OUTF, Kind::Out),
            arg("--export", OUTF, Kind::Out),
            OVERW
        ]
    ),
    command!(
        "script-run",
        "script-run",
        [],
        History,
        true,
        true,
        [
            "Run a script",
            "Ejecutar un guion",
            "Esegui uno script",
            "Skript ausführen",
            "Exécuter un script",
            "Executar um guião",
            "运行脚本",
            "スクリプトを実行"
        ],
        [
            need("", SCRIPTF, Kind::File("txt")),
            arg("--out", OUTF, Kind::Out),
            TEXT_ON,
            OVERW
        ]
    ),
    command!(
        "history-graph",
        "history-graph",
        [],
        History,
        true,
        true,
        [
            "Graph of dependencies",
            "Grafo de dependencias",
            "Grafo delle dipendenze",
            "Abhängigkeitsgraph",
            "Graphe des dépendances",
            "Grafo de dependências",
            "依赖关系图",
            "依存関係のグラフ"
        ],
        [PROJ]
    ),
    command!(
        "history-measure",
        "history-measure",
        [],
        History,
        true,
        true,
        [
            "Volume, surface, thinnest wall",
            "Volumen, superficie, pared mínima",
            "Volume, superficie, parete minima",
            "Volumen, Fläche, dünnste Wand",
            "Volume, surface, paroi minimale",
            "Volume, superfície, parede mínima",
            "体积、面积、最薄壁",
            "体積・表面積・最小肉厚"
        ],
        [
            PROJ,
            TEXT_ON,
            arg("--min-wall", LIMIT, Kind::Quantity("mm")),
            arg("--section", SECTIONPLANE, Kind::Text)
        ]
    ),
    command!(
        "drawing-check",
        "drawing-check",
        [],
        History,
        true,
        true,
        [
            "Check the drawing sheet",
            "Comprobar el plano",
            "Controlla la tavola",
            "Zeichnungsblatt prüfen",
            "Vérifier la mise en plan",
            "Verificar a folha",
            "检查图纸",
            "図面を検査"
        ],
        [PROJ, TEXT_ON]
    ),
    command!(
        "drawing-export",
        "drawing-export",
        [],
        History,
        true,
        true,
        [
            "Export the drawing sheet",
            "Exportar el plano",
            "Esporta la tavola",
            "Zeichnungsblatt ausgeben",
            "Exporter la mise en plan",
            "Exportar a folha",
            "导出图纸",
            "図面を出力"
        ],
        [
            PROJ,
            MESHOUT,
            arg(
                "--format",
                FORMAT,
                Kind::Choice(&["", "svg", "pdf", "dxf", "bom", "stack"])
            ),
            arg("--create", CREATEVIEWS, Kind::Flag(false)),
            arg("--sheet", NAME, Kind::Text),
            arg("--portrait", PORTRAIT, Kind::Flag(false)),
            arg("--scale", DRAWSCALE, Kind::Text),
            arg("--view", ONEVIEW, Kind::Text),
            arg("--hide", HIDELAYERS, Kind::Text),
            arg("--only", ONLYLAYERS, Kind::Text),
            arg("--force", FORCEW, Kind::Flag(false)),
            OVERW
        ]
    ),
    command!(
        "eh3d-info",
        "eh3d-info",
        [],
        Suite,
        true,
        true,
        [
            "What the suite file holds",
            "Contenido del archivo de la suite",
            "Contenuto del file della suite",
            "Inhalt der Suite-Datei",
            "Contenu du fichier de la suite",
            "Conteúdo do ficheiro da suite",
            "套件文件内容",
            "スイートファイルの内容"
        ],
        [SUITEF, TEXT_ON, arg("--key", KEY, Kind::File("pub"))]
    ),
    command!(
        "eh3d-save",
        "eh3d-save",
        [],
        Suite,
        true,
        false,
        [
            "Put the project in a suite file",
            "Guardar en archivo de la suite",
            "Salva nel file della suite",
            "In Suite-Datei speichern",
            "Mettre dans un fichier suite",
            "Guardar no ficheiro da suite",
            "存入套件文件",
            "スイートファイルに保存"
        ],
        [
            PROJ,
            MESHOUT,
            arg("--seal", NAME, Kind::Text),
            arg("--backup", BACKUPW, Kind::Flag(false)),
            OVERW
        ]
    ),
    command!(
        "eh3d-open",
        "eh3d-open",
        [],
        Suite,
        true,
        false,
        [
            "Take the project out",
            "Extraer el proyecto",
            "Estrai il progetto",
            "Projekt herausholen",
            "Extraire le projet",
            "Extrair o projeto",
            "提取项目",
            "プロジェクトを取り出す"
        ],
        [SUITEF, need("--out", OUTF, Kind::Out), OVERW]
    ),
    command!(
        "eh3d-new",
        "eh3d-new",
        [],
        Suite,
        true,
        true,
        [
            "Box round the board",
            "Caja alrededor de la placa",
            "Scatola intorno alla scheda",
            "Gehäuse um die Platine",
            "Boîtier autour de la carte",
            "Caixa em redor da placa",
            "围绕电路板建盒",
            "基板に合わせた箱"
        ],
        [
            SUITEF,
            arg("--gap", GAP, Kind::Quantity("mm")),
            arg("--headroom", HEIGHT, Kind::Quantity("mm")),
            arg("--post-height", HEIGHT, Kind::Quantity("mm")),
            arg(
                "--screw",
                DIAMETER,
                Kind::Choice(&["", "M2", "M2.5", "M3", "M4", "M5", "M6", "M8"])
            ),
            arg(
                "--kind",
                KINDW,
                Kind::Choice(&["", "insert", "self-tapping"])
            ),
            OVERW
        ]
    ),
    command!(
        "eh3d-board",
        "eh3d-board",
        [],
        Suite,
        true,
        true,
        [
            "Take the board again",
            "Volver a tomar la placa",
            "Riprendi la scheda",
            "Platine neu übernehmen",
            "Reprendre la carte",
            "Voltar a ler a placa",
            "重新读取电路板",
            "基板を取り込み直す"
        ],
        [SUITEF]
    ),
    command!(
        "eh3d-check",
        "eh3d-check",
        [],
        Suite,
        true,
        true,
        [
            "Check box against board",
            "Comprobar caja y placa",
            "Controlla scatola e scheda",
            "Gehäuse gegen Platine prüfen",
            "Vérifier boîtier et carte",
            "Verificar caixa e placa",
            "检查盒与板",
            "箱と基板を照合"
        ],
        [SUITEF, arg("--clearance", CLEARANCE, Kind::Quantity("mm"))]
    ),
    command!(
        "eh3d-openings",
        "eh3d-openings",
        [],
        Suite,
        true,
        true,
        [
            "Openings for the connectors",
            "Aberturas para conectores",
            "Aperture per i connettori",
            "Öffnungen für Stecker",
            "Ouvertures des connecteurs",
            "Aberturas para conectores",
            "接口开孔",
            "コネクタの開口"
        ],
        [
            SUITEF,
            arg("--clearance", CLEARANCE, Kind::Quantity("mm")),
            arg("--apply", APPLYBOX, Kind::Flag(false))
        ]
    ),
    command!(
        "eh3d-feature",
        "eh3d-feature",
        [],
        Suite,
        true,
        true,
        [
            "Extrusions and pockets",
            "Extrusiones y vaciados",
            "Estrusioni e tasche",
            "Extrusionen und Taschen",
            "Extrusions et poches",
            "Extrusões e cavidades",
            "拉伸与切除",
            "押し出しとポケット"
        ],
        [
            SUITEF,
            arg("--list", FEATLIST, Kind::Flag(false)),
            arg("--sketch-file", FEATFILE, Kind::File("phoenixsketch")),
            arg("--extrude", FEATEXTRUDE, Kind::Quantity("mm")),
            arg("--pocket", FEATPOCKET, Kind::Text),
            arg("--sketch", FEATSKETCH, Kind::Text),
            arg("--only", FEATONLY, Kind::Text),
            arg("--taper", DRAFTANGLEW, Kind::Quantity("deg")),
            arg("--name", FEATNAME, Kind::Text),
            arg("--remove", FEATREMOVE, Kind::Text)
        ]
    ),
    command!(
        "eh3d-publish",
        "eh3d-publish",
        [],
        Suite,
        true,
        true,
        [
            "Hand the box back",
            "Entregar la caja",
            "Consegna la scatola",
            "Gehäuse zurückgeben",
            "Rendre le boîtier",
            "Entregar a caixa",
            "发布盒体",
            "箱を引き渡す"
        ],
        [
            SUITEF,
            arg("--sheet-width", SHEETW, Kind::Quantity("mm")),
            arg("--gap", GAP, Kind::Quantity("mm"))
        ]
    ),
    command!(
        "eh3d-import",
        "eh3d-import",
        [],
        Suite,
        true,
        false,
        [
            "Keep a file of another program",
            "Guardar archivo de otro programa",
            "Conserva file di un altro programma",
            "Fremddatei aufnehmen",
            "Garder un fichier externe",
            "Guardar ficheiro externo",
            "保留外部文件",
            "他形式のファイルを保管"
        ],
        [SUITEF, need("", SECOND, Kind::File("step"))]
    ),
    command!(
        "eh3d-meta",
        "eh3d-meta",
        [],
        Suite,
        true,
        false,
        [
            "Title and description",
            "Título y descripción",
            "Titolo e descrizione",
            "Titel und Beschreibung",
            "Titre et description",
            "Título e descrição",
            "标题与说明",
            "タイトルと説明"
        ],
        [
            SUITEF,
            arg("--title", TITLEW, Kind::Text),
            arg("--description", DESCRIPTION, Kind::Text)
        ]
    ),
    command!(
        "eh3d-sign",
        "eh3d-sign",
        [],
        Suite,
        true,
        false,
        [
            "Sign the suite file",
            "Firmar el archivo de la suite",
            "Firma il file della suite",
            "Suite-Datei signieren",
            "Signer le fichier de la suite",
            "Assinar o ficheiro da suite",
            "签名套件文件",
            "スイートファイルに署名"
        ],
        [
            SUITEF,
            need("--key", KEY, Kind::File("key")),
            arg("--branch", NAME, Kind::Text),
            arg("--project", WHOLEPROJECT, Kind::Flag(false)),
            KEYPASS,
            arg("--replace-signature", REPLACESIG, Kind::Flag(false))
        ]
    ),
    command!(
        "eh3d-keygen",
        "eh3d-keygen",
        [],
        Suite,
        true,
        false,
        [
            "Make a signing key",
            "Crear clave de firma",
            "Crea chiave di firma",
            "Signaturschlüssel erzeugen",
            "Créer une clé de signature",
            "Criar chave de assinatura",
            "生成签名密钥",
            "署名鍵を作成"
        ],
        [need("--out", OUTF, Kind::Out), KEYPASS]
    ),
    command!(
        "eh3d-encrypt",
        "eh3d-encrypt",
        [],
        Suite,
        true,
        false,
        [
            "Encrypt a branch of the suite file",
            "Cifrar una rama del archivo de la suite",
            "Cifra un ramo del file della suite",
            "Zweig der Suite-Datei verschlüsseln",
            "Chiffrer une branche du fichier de la suite",
            "Cifrar um ramo do ficheiro da suite",
            "加密套件文件的分支",
            "スイートファイルのブランチを暗号化"
        ],
        [
            SUITEF,
            arg("--branch", NAME, Kind::Text),
            arg("--key-id", NAME, Kind::Text),
            KEYPASS
        ]
    ),
    command!(
        "eh3d-decrypt",
        "eh3d-decrypt",
        [],
        Suite,
        true,
        false,
        [
            "Decrypt a branch of the suite file",
            "Descifrar una rama del archivo de la suite",
            "Decifra un ramo del file della suite",
            "Zweig der Suite-Datei entschlüsseln",
            "Déchiffrer une branche du fichier de la suite",
            "Decifrar um ramo do ficheiro da suite",
            "解密套件文件的分支",
            "スイートファイルのブランチを復号"
        ],
        [SUITEF, arg("--branch", NAME, Kind::Text), KEYPASS]
    ),
    command!(
        "server-status",
        "server-status",
        [],
        Server,
        true,
        true,
        [
            "State of the server",
            "Estado del servidor",
            "Stato del server",
            "Zustand des Servers",
            "État du serveur",
            "Estado do servidor",
            "服务器状态",
            "サーバーの状態"
        ],
        [arg("--metrics", METRICS, Kind::Flag(false))]
    ),
    command!(
        "server-list",
        "server-list",
        [],
        Server,
        true,
        true,
        [
            "Projects on the server",
            "Proyectos del servidor",
            "Progetti sul server",
            "Projekte auf dem Server",
            "Projets du serveur",
            "Projetos no servidor",
            "服务器上的项目",
            "サーバーのプロジェクト"
        ],
        [arg("", NAME, Kind::Text), USERA, PASS]
    ),
    command!(
        "server-save",
        "server-save",
        [],
        Server,
        true,
        true,
        [
            "Save on the server",
            "Guardar en el servidor",
            "Salva sul server",
            "Auf dem Server speichern",
            "Enregistrer sur le serveur",
            "Guardar no servidor",
            "保存到服务器",
            "サーバーに保存"
        ],
        [
            PROJ,
            arg("--name", NAME, Kind::Text),
            arg("--comment", COMMENT, Kind::Text),
            OVERW,
            USERA,
            PASS
        ]
    ),
    command!(
        "server-load",
        "server-load",
        [],
        Server,
        true,
        true,
        [
            "Load from the server",
            "Cargar del servidor",
            "Carica dal server",
            "Vom Server laden",
            "Charger depuis le serveur",
            "Carregar do servidor",
            "从服务器载入",
            "サーバーから読込"
        ],
        [
            need("", NAME, Kind::Text),
            need("--out", OUTF, Kind::Out),
            OVERW,
            USERA,
            PASS
        ]
    ),
    command!(
        "server-report",
        "server-report",
        [],
        Server,
        true,
        true,
        [
            "Send a report",
            "Enviar un informe",
            "Invia un rapporto",
            "Bericht senden",
            "Envoyer un rapport",
            "Enviar um relatório",
            "发送报告",
            "レポートを送信"
        ],
        [
            need("", NAME, Kind::Text),
            need("--from", FILEIN, Kind::File("")),
            arg("--report", NAME, Kind::Text),
            arg("--comment", COMMENT, Kind::Text),
            USERA,
            PASS
        ]
    ),
    command!(
        "server-check",
        "server-check",
        [],
        Server,
        true,
        true,
        [
            "Check on the CAD station",
            "Comprobar en la estación CAD",
            "Controlla sulla stazione CAD",
            "Auf der CAD-Station prüfen",
            "Vérifier sur la station CAO",
            "Verificar na estação CAD",
            "在 CAD 工位检查",
            "CADステーションで検査"
        ],
        [
            PROJ,
            arg("--name", NAME, Kind::Text),
            arg("--kind", KINDW, Kind::Choice(&["check", "report"])),
            USERA,
            PASS
        ]
    ),
    command!(
        "server-contract",
        "server-contract",
        [],
        Server,
        false,
        true,
        [
            "What the server would read",
            "Lo que leería el servidor",
            "Cosa leggerebbe il server",
            "Was der Server liest",
            "Ce que lirait le serveur",
            "O que o servidor leria",
            "服务器读取的内容",
            "サーバーが読む内容"
        ],
        [PROJ, arg("--name", NAME, Kind::Text)]
    ),
    command!(
        "mesh-split",
        "mesh-split",
        [],
        Mesh,
        true,
        true,
        [
            "Split into separate pieces",
            "Separar en piezas sueltas",
            "Dividi in pezzi separati",
            "In Einzelteile zerlegen",
            "Séparer en pièces",
            "Separar em peças",
            "拆分为独立零件",
            "部品ごとに分割"
        ],
        [
            MESHIN,
            MESHOUT,
            arg("--ascii", ASCIIW, Kind::Flag(false)),
            OVERW
        ]
    ),
    command!(
        "mesh-merge",
        "mesh-merge",
        [],
        Mesh,
        true,
        true,
        [
            "Merge files into one",
            "Unir archivos en uno",
            "Unisci file in uno",
            "Dateien zusammenführen",
            "Fusionner des fichiers",
            "Juntar ficheiros num só",
            "合并为一个文件",
            "ファイルを一つにまとめる"
        ],
        [
            need("", FILEIN, Kind::Files),
            need("--out", OUTF, Kind::Out),
            arg("--ascii", ASCIIW, Kind::Flag(false)),
            OVERW
        ]
    ),
    command!(
        "mesh-overhang",
        "mesh-overhang",
        [],
        Mesh,
        true,
        true,
        [
            "Overhang and contact area",
            "Voladizos y área de apoyo",
            "Sbalzi e area di appoggio",
            "Überhang und Auflagefläche",
            "Porte-à-faux et surface d'appui",
            "Saliências e área de apoio",
            "悬垂与接触面积",
            "オーバーハングと接触面積"
        ],
        [MESHIN, arg("--angle", OVERHANGW, Kind::Text)]
    ),
    command!(
        "mesh-orient",
        "mesh-orient",
        [],
        Mesh,
        true,
        true,
        [
            "Best side to print on",
            "Mejor cara para imprimir",
            "Lato migliore per stampare",
            "Beste Seite zum Drucken",
            "Meilleure face d'impression",
            "Melhor face para imprimir",
            "最佳打印朝向",
            "最適な造形面"
        ],
        [MESHIN, arg("--angle", OVERHANGW, Kind::Text), OUT, OVERW]
    ),
    command!(
        "mesh-filament",
        "mesh-filament",
        [],
        Mesh,
        true,
        true,
        [
            "Filament and cost",
            "Filamento y coste",
            "Filamento e costo",
            "Filament und Kosten",
            "Filament et coût",
            "Filamento e custo",
            "耗材与费用",
            "フィラメントと費用"
        ],
        [
            MESHIN,
            arg("--material", MATERIAL, Kind::Text),
            arg("--density", DENSITY, Kind::Text),
            arg("--diameter", FILDIAW, Kind::Quantity("mm")),
            arg("--price", PRICEW, Kind::Text)
        ]
    ),
    command!(
        "sketch-gear",
        "sketch-gear",
        [],
        Sketch,
        true,
        false,
        [
            "Spur gear outline",
            "Contorno de engranaje recto",
            "Profilo di ruota dentata",
            "Stirnrad-Umriss",
            "Contour d'engrenage droit",
            "Contorno de engrenagem reta",
            "直齿轮轮廓",
            "平歯車の輪郭"
        ],
        [
            need("", OUTF, Kind::Out),
            need("--module", MODULEW, Kind::Quantity("mm")),
            need("--teeth", TEETHW, Kind::Count(5, 400)),
            arg("--pressure", PRESSUREW, Kind::Text),
            arg("--bore", BOREW, Kind::Quantity("mm")),
            arg("--mate", MATEW, Kind::Count(5, 400)),
            OVERW
        ]
    ),
    command!(
        "sketch-polygon",
        "sketch-polygon",
        [],
        Sketch,
        true,
        false,
        [
            "Regular polygon",
            "Polígono regular",
            "Poligono regolare",
            "Regelmäßiges Vieleck",
            "Polygone régulier",
            "Polígono regular",
            "正多边形",
            "正多角形"
        ],
        [
            need("", OUTF, Kind::Out),
            need("--sides", SIDESW, Kind::Count(3, 360)),
            arg("--across-flats", FLATSW, Kind::Quantity("mm")),
            arg("--across-corners", CORNERSW, Kind::Quantity("mm")),
            arg("--center", CENTER, Kind::Text),
            arg("--turn", ANGLE, Kind::Text),
            OVERW
        ]
    ),
    command!(
        "sketch-slot",
        "sketch-slot",
        [],
        Sketch,
        true,
        false,
        [
            "Slot with round ends",
            "Ranura de extremos redondos",
            "Asola con estremità tonde",
            "Langloch",
            "Rainure à bouts ronds",
            "Rasgo de topos redondos",
            "腰形槽",
            "長穴"
        ],
        [
            need("", OUTF, Kind::Out),
            need("--length", LENGTHW2, Kind::Quantity("mm")),
            need("--width", WIDTHW2, Kind::Quantity("mm")),
            arg("--center", CENTER, Kind::Text),
            arg("--turn", ANGLE, Kind::Text),
            OVERW
        ]
    ),
    command!(
        "sketch-holes",
        "sketch-holes",
        [],
        Sketch,
        true,
        false,
        [
            "Grid of holes",
            "Rejilla de taladros",
            "Griglia di fori",
            "Lochraster",
            "Grille de trous",
            "Grelha de furos",
            "孔阵列图",
            "穴の格子"
        ],
        [
            need("", OUTF, Kind::Out),
            need("--columns", COLUMNSW, Kind::Count(1, 1000)),
            need("--rows", ROWSW, Kind::Count(1, 1000)),
            need("--step", STEPXY, Kind::Text),
            need("--diameter", DIAMETER, Kind::Quantity("mm")),
            arg("--start", STARTXY, Kind::Text),
            OVERW
        ]
    ),
    command!(
        "flat-length",
        "flat-length",
        [],
        Utilities,
        true,
        false,
        [
            "Flat length of a bent strip",
            "Desarrollo de una chapa plegada",
            "Sviluppo di una lamiera piegata",
            "Gestreckte Länge eines Biegeteils",
            "Développé d'une tôle pliée",
            "Planificação de chapa dobrada",
            "折弯件展开长度",
            "曲げ板の展開長"
        ],
        [
            need("", LEGSW, Kind::Several),
            need("--thickness", THICKW, Kind::Quantity("mm")),
            need("--radius", RADIUSW, Kind::Quantity("mm")),
            arg("--k", KFACTORW, Kind::Text)
        ]
    ),
    command!(
        "stock-mass",
        "stock-mass",
        [],
        Utilities,
        true,
        true,
        [
            "Mass of bar and tube",
            "Masa de barra y tubo",
            "Massa di barre e tubi",
            "Masse von Stangen und Rohren",
            "Masse de barres et tubes",
            "Massa de barras e tubos",
            "棒材与管材质量",
            "棒材・管材の質量"
        ],
        [
            arg("--round", ROUNDW, Kind::Quantity("mm")),
            arg("--rect", RECTW, Kind::Text),
            arg("--wall", WALLW, Kind::Quantity("mm")),
            need("--length", LENGTHW2, Kind::Quantity("mm")),
            arg("--material", MATERIAL, Kind::Text),
            arg("--density", DENSITY, Kind::Text),
            arg("--count", COUNT, Kind::Count(1, 100000))
        ]
    ),
    command!(
        "spring-rate",
        "spring-rate",
        [],
        Utilities,
        true,
        false,
        [
            "Compression spring",
            "Muelle de compresión",
            "Molla di compressione",
            "Druckfeder",
            "Ressort de compression",
            "Mola de compressão",
            "压缩弹簧",
            "圧縮ばね"
        ],
        [
            need("--wire", WIREW, Kind::Quantity("mm")),
            need("--outer", OUTERW, Kind::Quantity("mm")),
            need("--coils", COILSW, Kind::Text),
            need("--modulus", MODULUSW, Kind::Text),
            arg("--travel", TRAVELW, Kind::Quantity("mm"))
        ]
    ),
    command!(
        "beam-deflection",
        "beam-deflection",
        [],
        Utilities,
        true,
        false,
        [
            "Beam deflection",
            "Flecha de una viga",
            "Freccia di una trave",
            "Durchbiegung eines Balkens",
            "Flèche d'une poutre",
            "Flecha de uma viga",
            "梁的挠度",
            "はりのたわみ"
        ],
        [
            need(
                "--support",
                SUPPORTW,
                Kind::Choice(&["cantilever", "simple"])
            ),
            arg("--round", ROUNDW, Kind::Quantity("mm")),
            arg("--rect", RECTW, Kind::Text),
            arg("--wall", WALLW, Kind::Quantity("mm")),
            need("--length", LENGTHW2, Kind::Quantity("mm")),
            need("--load", LOADW, Kind::Text),
            need("--modulus", MODULUSW, Kind::Text)
        ]
    ),
    command!(
        "tap-drill",
        "tap-drill",
        [],
        Utilities,
        true,
        false,
        [
            "Tap drill",
            "Broca para roscar",
            "Foro di maschiatura",
            "Kernlochbohrer",
            "Avant-trou de taraudage",
            "Broca para roscar",
            "攻丝底孔",
            "ねじ下穴"
        ],
        [
            need("", DIAMETER, Kind::Text),
            need("", PITCHW2, Kind::Text),
            arg("--drill", DRILLW, Kind::Quantity("mm"))
        ]
    ),
    command!(
        "convert",
        "convert",
        [],
        Utilities,
        true,
        false,
        [
            "Convert units and angles",
            "Convertir unidades y ángulos",
            "Converti unità e angoli",
            "Einheiten und Winkel umrechnen",
            "Convertir unités et angles",
            "Converter unidades e ângulos",
            "单位与角度换算",
            "単位・角度の換算"
        ],
        [
            need("", QUANTITYIN, Kind::Text),
            arg(
                "--to",
                UNIT,
                Kind::Choice(&["", "nm", "um", "mm", "cm", "m", "in", "mil", "deg", "dms"])
            ),
            arg("--decimals", DECIMALS, Kind::Count(0, 12)),
            arg(
                "--fraction",
                FRACTION,
                Kind::Choice(&["", "1", "2", "4", "8", "16", "32", "64", "128"])
            )
        ]
    ),
    command!(
        "bolt-circle",
        "bolt-circle",
        [],
        Utilities,
        true,
        false,
        [
            "Bolt circle",
            "Círculo de taladros",
            "Cerchio di fori",
            "Lochkreis",
            "Cercle de perçage",
            "Círculo de furos",
            "螺栓圆",
            "ボルト円"
        ],
        [
            need("--count", COUNT, Kind::Count(1, 360)),
            need("--diameter", DIAMETER, Kind::Quantity("mm")),
            arg("--start", ANGLE, Kind::Quantity("")),
            arg("--center", CENTER, Kind::Text),
            arg("--dxf", DXFW, Kind::Out),
            arg("--hole", HOLEW, Kind::Quantity("mm")),
            TEXT_ON,
            OVERW
        ]
    ),
    command!(
        "iso-fit",
        "iso-fit",
        [],
        Utilities,
        true,
        false,
        [
            "ISO tolerances and fits",
            "Tolerancias y ajustes ISO",
            "Tolleranze e accoppiamenti ISO",
            "ISO-Toleranzen und Passungen",
            "Tolérances et ajustements ISO",
            "Tolerâncias e ajustamentos ISO",
            "ISO 公差与配合",
            "ISO 公差とはめあい"
        ],
        [
            need("", DIAMETER, Kind::Quantity("")),
            need("", KINDW, Kind::Text),
            arg("--table", FILEIN, Kind::File("csv")),
            arg("--csv", ASCSV, Kind::Flag(false))
        ]
    ),
    command!(
        "mesh-bool",
        "mesh-bool",
        [],
        Mesh,
        true,
        true,
        [
            "Union, difference or intersection of solids",
            "Unión, diferencia o intersección de sólidos",
            "Unione, differenza o intersezione di solidi",
            "Vereinigung, Differenz oder Schnitt von Körpern",
            "Union, différence ou intersection de solides",
            "União, diferença ou interseção de sólidos",
            "实体的并集、差集或交集",
            "ソリッドの和・差・積"
        ],
        [
            MESHIN,
            need("", SECOND, Kind::File("stl")),
            MESHOUT,
            need(
                "--op",
                OPERATIONW,
                Kind::Choice(&["union", "difference", "intersection"])
            ),
            arg("--ascii", ASCIIW, Kind::Flag(false)),
            OVERW
        ]
    ),
    command!(
        "mesh-round",
        "mesh-round",
        [],
        Mesh,
        true,
        true,
        [
            "Round a straight edge",
            "Redondear una arista recta",
            "Arrotonda uno spigolo retto",
            "Gerade Kante verrunden",
            "Arrondir une arête droite",
            "Arredondar uma aresta reta",
            "给直边倒圆",
            "直線のエッジを丸める"
        ],
        [
            MESHIN,
            MESHOUT,
            need("--edge", EDGEW, Kind::Text),
            need("--radius", RADIUSW, Kind::Quantity("mm")),
            arg("--segments", SEGMENTSW, Kind::Count(8, 720)),
            OVERW
        ]
    ),
    command!(
        "mesh-round-rim",
        "mesh-round-rim",
        [],
        Mesh,
        true,
        true,
        [
            "Round a circular rim",
            "Redondear un borde circular",
            "Arrotonda un bordo circolare",
            "Kreisförmigen Rand verrunden",
            "Arrondir un bord circulaire",
            "Arredondar um bordo circular",
            "给圆形边缘倒圆",
            "円形のふちを丸める"
        ],
        [
            MESHIN,
            MESHOUT,
            need("--centre", CENTREW, Kind::Text),
            need("--axis", RIMAXISW, Kind::Choice(&["x", "y", "z"])),
            need("--circle", CIRCLEW, Kind::Quantity("mm")),
            need("--radius", RADIUSW, Kind::Quantity("mm")),
            arg("--segments", SEGMENTSW, Kind::Count(8, 720)),
            OVERW
        ]
    ),
    command!(
        "mesh-draft",
        "mesh-draft",
        [],
        Mesh,
        true,
        true,
        [
            "Add draft to the side faces",
            "Añadir desmoldeo a las caras laterales",
            "Sformo alle facce laterali",
            "Entformungsschräge an den Seitenflächen",
            "Dépouille des faces latérales",
            "Ângulo de saída nas faces laterais",
            "给侧面加出模斜度",
            "側面にドラフト角を付ける"
        ],
        [
            MESHIN,
            MESHOUT,
            need("--axis", PULLAXISW, Kind::Choice(&["x", "y", "z"])),
            need("--neutral", NEUTRALW, Kind::Quantity("mm")),
            need("--angle", DRAFTANGLEW, Kind::Text),
            OVERW
        ]
    ),
    command!(
        "idf-import",
        "idf-import",
        [],
        Suite,
        true,
        true,
        [
            "Read an IDF board",
            "Leer una placa IDF",
            "Leggi una scheda IDF",
            "Eine IDF-Platine lesen",
            "Lire une carte IDF",
            "Ler uma placa IDF",
            "读取 IDF 电路板",
            "IDF 基板を読み込む"
        ],
        [
            need("", EMNW, Kind::File("emn")),
            MESHOUT,
            arg("--library", EMPW, Kind::File("emp")),
            arg("--holes", IDFHOLESW, Kind::Choice(&["mtg", "npth", "all"])),
            arg("--project", IDFBOXW, Kind::Out),
            arg("--drawing", IDFDRAWW, Kind::Out),
            OVERW
        ]
    ),
    command!(
        "idf-export",
        "idf-export",
        [],
        Suite,
        true,
        true,
        [
            "Write a board as IDF",
            "Escribir una placa como IDF",
            "Scrivi una scheda come IDF",
            "Eine Platine als IDF schreiben",
            "Écrire une carte en IDF",
            "Escrever uma placa em IDF",
            "将电路板写为 IDF",
            "基板を IDF で書き出す"
        ],
        [
            need("", SUITEBOARDW, Kind::File("json")),
            MESHOUT,
            arg("--library", EMPW, Kind::Out),
            OVERW
        ]
    ),
    command!(
        "mesh-draft-check",
        "mesh-draft-check",
        [],
        Mesh,
        true,
        true,
        [
            "Check a mould of two halves",
            "Comprobar un molde de dos mitades",
            "Controlla uno stampo in due metà",
            "Zweiteilige Form prüfen",
            "Vérifier un moule en deux parties",
            "Verificar um molde de duas metades",
            "检查两半模具",
            "2 分割の型を検査"
        ],
        [
            MESHIN,
            need("--axis", PULLAXISW, Kind::Choice(&["x", "y", "z"])),
            arg("--angle", DRAFTANGLEW, Kind::Text)
        ]
    ),
    command!(
        "mesh-thread",
        "mesh-thread",
        [],
        Mesh,
        true,
        true,
        [
            "Threaded rod",
            "Varilla roscada",
            "Barra filettata",
            "Gewindestange",
            "Tige filetée",
            "Varão roscado",
            "螺纹杆",
            "ねじ棒"
        ],
        [
            MESHOUT,
            need("--diameter", DIAMETER, Kind::Quantity("mm")),
            need("--pitch", PITCHW, Kind::Quantity("mm")),
            need("--length", LENGTHW, Kind::Quantity("mm")),
            arg("--segments", SEGMENTSW, Kind::Count(8, 256)),
            OVERW
        ]
    ),
    command!(
        "sketch-ellipse",
        "sketch-ellipse",
        [],
        Sketch,
        true,
        true,
        [
            "Ellipse as a drawing",
            "Elipse como dibujo",
            "Ellisse come disegno",
            "Ellipse als Zeichnung",
            "Ellipse en dessin",
            "Elipse como desenho",
            "椭圆图形",
            "楕円の図面"
        ],
        [
            need("", OUTF, Kind::Out),
            need("--semi-a", SEMIAW, Kind::Quantity("mm")),
            need("--semi-b", SEMIBW, Kind::Quantity("mm")),
            arg("--center", CENTER, Kind::Text),
            arg("--turn", ANGLE, Kind::Text),
            arg("--tolerance", TOLERANCEW, Kind::Quantity("mm")),
            OVERW
        ]
    ),
    command!(
        "sketch-spline",
        "sketch-spline",
        [],
        Sketch,
        true,
        true,
        [
            "Spline as a drawing",
            "Spline como dibujo",
            "Spline come disegno",
            "Spline als Zeichnung",
            "Spline en dessin",
            "Spline como desenho",
            "样条曲线图形",
            "スプラインの図面"
        ],
        [
            need("", OUTF, Kind::Out),
            need("--points", POINTSXY, Kind::Text),
            arg("--closed", CLOSEDW, Kind::Flag(false)),
            arg("--tolerance", TOLERANCEW, Kind::Quantity("mm")),
            OVERW
        ]
    ),
    command!(
        "tolerance-stack",
        "tolerance-stack",
        [],
        Utilities,
        true,
        false,
        [
            "Stack of tolerances",
            "Acumulación de tolerancias",
            "Accumulo di tolleranze",
            "Toleranzkette",
            "Cumul de tolérances",
            "Acumulação de tolerâncias",
            "公差累积",
            "公差の累積"
        ],
        [
            need("", LINKSW, Kind::Several),
            arg("--min", MINGAPW, Kind::Text),
            arg("--max", MAXGAPW, Kind::Text),
            arg("--csv", ASCSV, Kind::Flag(false))
        ]
    ),
    command!(
        "section-broken",
        "section-broken",
        [],
        Mesh,
        true,
        true,
        [
            "Section along a broken plane",
            "Sección por plano quebrado",
            "Sezione con piano spezzato",
            "Schnitt in versetzten Ebenen",
            "Coupe à plans successifs",
            "Corte por plano quebrado",
            "转折剖面",
            "折れ断面"
        ],
        [
            MESHIN,
            need("--axis", AXIS, Kind::Choice(AXES)),
            need("--planes", PLANESW, Kind::Text),
            arg("--svg", OUTF, Kind::Out),
            arg("--dxf", OUTF, Kind::Out),
            OVERW
        ]
    ),
    command!(
        "drawing-symbol",
        "drawing-symbol",
        [],
        Export,
        true,
        true,
        [
            "Roughness or weld symbol",
            "Símbolo de rugosidad o de soldadura",
            "Simbolo di rugosità o di saldatura",
            "Rauheits- oder Schweißzeichen",
            "Symbole de rugosité ou de soudure",
            "Símbolo de rugosidade ou de soldadura",
            "粗糙度或焊接符号",
            "粗さ・溶接記号"
        ],
        [
            need("", OUTF, Kind::Out),
            arg("--roughness", ROUGHAT, Kind::Text),
            arg(
                "--machining",
                MACHININGW,
                Kind::Choice(&["", "any", "required", "prohibited"])
            ),
            arg("--text", TEXTW, Kind::Text),
            arg("--weld", WELDTIP, Kind::Text),
            arg("--from", WELDFROM, Kind::Text),
            arg(
                "--kind",
                KINDW,
                Kind::Choice(&[
                    "", "fillet", "square", "v", "u", "bevel", "j", "spot", "seam", "plug", "back"
                ])
            ),
            arg("--size", SIZEW, Kind::Text),
            arg("--other-side", OTHERSIDE, Kind::Flag(false)),
            arg("--both-sides", BOTHSIDES, Kind::Flag(false)),
            arg(
                "--contour",
                CONTOURW,
                Kind::Choice(&["", "flush", "convex", "concave"])
            ),
            arg("--tail", TAILW, Kind::Text),
            arg(
                "--lay",
                LAYW,
                Kind::Choice(&[
                    "",
                    "parallel",
                    "perpendicular",
                    "crossed",
                    "multi",
                    "circular",
                    "radial",
                    "particulate"
                ])
            ),
            arg("--allowance", ALLOWANCEW, Kind::Text),
            arg("--all-around", ALLAROUND, Kind::Flag(false)),
            arg("--field", FIELDW, Kind::Flag(false)),
            arg("--height", TEXTH, Kind::Quantity("mm")),
            OVERW
        ]
    ),
    command!(
        "measure",
        "measure",
        [],
        Utilities,
        true,
        false,
        [
            "Measure between typed points",
            "Medir entre puntos escritos",
            "Misura tra punti digitati",
            "Zwischen Punkten messen",
            "Mesurer entre points saisis",
            "Medir entre pontos escritos",
            "测量输入的点",
            "入力した点を測定"
        ],
        [
            need("", KINDW, Kind::Choice(&["distance", "angle"])),
            need("", POINTS, Kind::Several)
        ]
    ),
    command!(
        "config-diff",
        "config-diff",
        [],
        Utilities,
        true,
        false,
        [
            "Compare a settings file",
            "Comparar archivo de ajustes",
            "Confronta file impostazioni",
            "Einstellungsdatei vergleichen",
            "Comparer un fichier de réglages",
            "Comparar ficheiro de definições",
            "比较设置文件",
            "設定ファイルを比較"
        ],
        [need("", FILEIN, Kind::File("cfg")), TEXT_ON]
    ),
];

/// The command with an id.
pub fn command(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|c| c.id == id)
}

/// What a form starts with: the switches and the choices a command cannot do without.
pub fn blank(command: &Command) -> Vec<String> {
    command
        .args
        .iter()
        .map(|a| match a.kind {
            Kind::Flag(true) => "on".to_string(),
            Kind::Choice(values) if a.required => values.first().copied().unwrap_or("").to_string(),
            _ => String::new(),
        })
        .collect()
}

/// A line of arguments ready to run.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Line {
    /// The arguments after the name of the program.
    pub args: Vec<String>,
    /// The password of the server, for the environment.
    pub server_password: Option<String>,
    /// The password of a key, for the standard input.
    pub key_password: Option<String>,
}

/// The line of a filled form. The error is the place of the first field that is needed and empty.
pub fn line(
    command: &Command,
    values: &[String],
    lang: &str,
    config: Option<&str>,
) -> Result<Line, usize> {
    let mut out = Line::default();
    out.args.push(command.name.to_string());
    out.args
        .extend(command.fixed.iter().map(|s| (*s).to_string()));
    for (i, a) in command.args.iter().enumerate() {
        let value = values.get(i).map_or("", String::as_str);
        // the spaces of a password are part of it
        let value = match a.kind {
            Kind::ServerPassword | Kind::KeyPassword => value,
            _ => value.trim(),
        };
        if value.is_empty() {
            if a.required {
                return Err(i);
            }
            continue;
        }
        let option = !a.flag.is_empty();
        match a.kind {
            Kind::Flag(_) => {
                if value == "on" {
                    out.args.push(a.flag.to_string());
                }
            }
            Kind::ServerPassword => out.server_password = Some(value.to_string()),
            Kind::KeyPassword => {
                out.args.push(a.flag.to_string());
                out.key_password = Some(value.to_string());
            }
            Kind::Several => out
                .args
                .extend(value.split_whitespace().map(str::to_string)),
            Kind::Files => out.args.extend(
                value
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_string),
            ),
            _ => {
                if option {
                    out.args.push(a.flag.to_string());
                }
                out.args.push(value.to_string());
            }
        }
    }
    if command.lang {
        out.args.extend(["--lang".to_string(), lang.to_string()]);
    }
    if let (true, Some(path)) = (command.config, config) {
        out.args.extend(["--config".to_string(), path.to_string()]);
    }
    Ok(out)
}

/// Whether the form of a command needs a field of its own for the password of an encrypted branch:
/// it names a file of the suite, has no password field among its own and is not one of the server,
/// which do not take it.
pub fn takes_branch_password(command: &Command, values: &[String]) -> bool {
    command.group != Group::Server
        && command.args.iter().all(|a| a.kind != Kind::KeyPassword)
        && values
            .iter()
            .flat_map(|v| v.lines())
            .any(|v| v.trim().to_ascii_lowercase().ends_with(".eh3d"))
}

/// The line with the password of an encrypted branch, when one was typed.
pub fn with_branch_password(mut line: Line, password: &str) -> Line {
    if !password.is_empty() {
        line.args.push("--password-stdin".to_string());
        line.key_password = Some(password.to_string());
    }
    line
}

/// What the field of a password is called.
pub fn password_label() -> &'static Words {
    PASSWORD
}

/// The functions that do not exist yet, in the order of `docs/NOT_YET.md`: they are shown off in the window.
pub const NOT_YET: &[Words] = &[
    [
        "General geometry kernel and free surfaces",
        "Núcleo geométrico general y superficies libres",
        "Kernel geometrico generale e superfici libere",
        "Allgemeiner Geometriekern und Freiformflächen",
        "Noyau géométrique général et surfaces libres",
        "Núcleo geométrico geral e superfícies livres",
        "通用几何内核与自由曲面",
        "汎用形状カーネルと自由曲面",
    ],
    [
        "Booleans of any solids in the history",
        "Booleanas de sólidos cualesquiera en el historial",
        "Booleane di solidi qualsiasi nella cronologia",
        "Boolesche Operationen beliebiger Körper im Verlauf",
        "Booléennes de solides quelconques dans l'historique",
        "Booleanas de quaisquer sólidos no histórico",
        "历史中的任意实体布尔运算",
        "履歴での任意ソリッドのブーリアン",
    ],
    [
        "Loops over data and functions in scripts",
        "Bucles sobre datos y funciones en los guiones",
        "Cicli sui dati e funzioni negli script",
        "Schleifen über Daten und Funktionen in Skripten",
        "Boucles sur des données et fonctions dans les scripts",
        "Ciclos sobre dados e funções nos guiões",
        "脚本中的数据循环与函数",
        "スクリプトでのデータ繰り返しと関数",
    ],
    [
        "Finite elements and fluid flow",
        "Elementos finitos y fluidos",
        "Elementi finiti e fluidodinamica",
        "FEM und Strömung",
        "Éléments finis et fluides",
        "Elementos finitos e fluidos",
        "有限元与流体",
        "有限要素・流体解析",
    ],
    [
        "Functions of your own in formulas",
        "Funciones propias en las fórmulas",
        "Funzioni proprie nelle formule",
        "Eigene Funktionen in Formeln",
        "Fonctions personnelles dans les formules",
        "Funções próprias nas fórmulas",
        "公式中的自定义函数",
        "数式の独自関数",
    ],
    [
        "Ribs, gussets and other supports",
        "Nervios, cartelas y otros soportes",
        "Nervature e altri supporti",
        "Rippen und weitere Stützen",
        "Nervures et autres supports",
        "Nervuras e outros apoios",
        "加强筋与其他支撑",
        "リブと支持形状",
    ],
    [
        "Snaps and tabs for the lid",
        "Clips y pestañas para la tapa",
        "Scatti e linguette per il coperchio",
        "Schnapphaken für den Deckel",
        "Clips et languettes du couvercle",
        "Encaixes e patilhas para a tampa",
        "盖子卡扣",
        "ふたのスナップ",
    ],
    [
        "Tapered, symmetric or partial extrusion",
        "Extrusión cónica, simétrica o parcial",
        "Estrusione conica, simmetrica o parziale",
        "Konische, symmetrische, teilweise Extrusion",
        "Extrusion conique, symétrique ou partielle",
        "Extrusão cónica, simétrica ou parcial",
        "锥形、对称或部分拉伸",
        "テーパー・対称・部分押し出し",
    ],
    [
        "Sketch on an offset plane or a feature face",
        "Croquis en plano desfasado o cara",
        "Schizzo su piano sfalsato o faccia",
        "Skizze auf versetzter Ebene oder Fläche",
        "Esquisse sur plan décalé ou face",
        "Esboço em plano desviado ou face",
        "偏置平面或特征面上草图",
        "オフセット面へのスケッチ",
    ],
    [
        "Several sketches shown together",
        "Varios croquis a la vez",
        "Più schizzi insieme",
        "Mehrere Skizzen zugleich",
        "Plusieurs esquisses ensemble",
        "Vários esboços em simultâneo",
        "同时显示多个草图",
        "複数スケッチの同時表示",
    ],
    [
        "Mates between faces and moving joints",
        "Uniones entre caras y articulaciones",
        "Vincoli tra facce e giunti mobili",
        "Flächenverknüpfungen und Gelenke",
        "Contraintes entre faces et liaisons",
        "Uniões entre faces e juntas",
        "面配合与运动副",
        "面の合致と可動ジョイント",
    ],
    [
        "Pin, louvred or tapered fins",
        "Aletas de espiga, rejilla o cónicas",
        "Alette a perno o rastremate",
        "Stift- und konische Rippen",
        "Ailettes picots ou effilées",
        "Alhetas em pino ou cónicas",
        "针状与锥形散热片",
        "ピン・テーパーフィン",
    ],
    [
        "Centre of mass with fins",
        "Centro de masas con aletas",
        "Baricentro con alette",
        "Schwerpunkt mit Rippen",
        "Centre de gravité avec ailettes",
        "Centro de massa com alhetas",
        "含散热片的质心",
        "フィンを含む重心",
    ],
    [
        "Several boards in one box",
        "Varias placas en una caja",
        "Più schede in una scatola",
        "Mehrere Platinen im Gehäuse",
        "Plusieurs cartes dans un boîtier",
        "Várias placas numa caixa",
        "一盒多板",
        "1つの箱に複数基板",
    ],
    [
        "Rounded edges of lid and floor",
        "Aristas redondeadas de tapa y suelo",
        "Spigoli raccordati di coperchio e fondo",
        "Verrundete Deckel- und Bodenkanten",
        "Arêtes arrondies du couvercle et du fond",
        "Arestas arredondadas da tampa e do fundo",
        "盖与底的圆角棱边",
        "ふたと底の角丸",
    ],
    [
        "T-slot, tube and angle profiles, nuts and washers",
        "Perfiles en T, tubo y ángulo, tuercas y arandelas",
        "Profili a T, tubi, dadi e rondelle",
        "T-Nut-, Rohr- und Winkelprofile, Muttern",
        "Profilés, tubes, écrous et rondelles",
        "Perfis em T, tubo, porcas e anilhas",
        "T 型材、管材、螺母垫圈",
        "Tスロット材・管・ナット",
    ],
    [
        "Threads and holes in profiles",
        "Roscas y taladros en perfiles",
        "Filetti e fori nei profili",
        "Gewinde und Bohrungen in Profilen",
        "Filetages et trous dans les profilés",
        "Roscas e furos em perfis",
        "型材螺纹与孔",
        "ねじと型材の穴",
    ],
    [
        "Exact shared volume and true screw heads",
        "Volumen común exacto y cabezas reales",
        "Volume comune esatto e teste reali",
        "Exaktes Schnittvolumen, echte Köpfe",
        "Volume commun exact et vraies têtes",
        "Volume comum exato e cabeças reais",
        "精确干涉体积与真实螺钉头",
        "正確な干渉体積と頭形状",
    ],
    [
        "Library inside the project and library editor",
        "Biblioteca en el proyecto y su editor",
        "Libreria nel progetto ed editor",
        "Bibliothek im Projekt und Editor",
        "Bibliothèque dans le projet et éditeur",
        "Biblioteca no projeto e editor",
        "项目内零件库与编辑器",
        "プロジェクト内ライブラリと編集",
    ],
    [
        "Exact moments of rounded edges",
        "Momentos exactos de aristas tratadas",
        "Momenti esatti degli spigoli",
        "Exakte Momente verrundeter Kanten",
        "Moments exacts des arêtes traitées",
        "Momentos exatos de arestas",
        "圆角棱边的精确惯量",
        "角丸の正確なモーメント",
    ],
    [
        "Self-intersection test and exact union",
        "Prueba de autointersección y unión exacta",
        "Test di autointersezione e unione esatta",
        "Selbstschnittprüfung, exakte Vereinigung",
        "Auto-intersection et union exacte",
        "Teste de autointerseção e união exata",
        "自相交检查与精确并集",
        "自己交差検査と正確な和",
    ],
    [
        "3D sweep paths and arcs at corners",
        "Recorridos 3D y esquinas en arco",
        "Percorsi 3D e angoli ad arco",
        "3D-Pfade und Bogenecken",
        "Chemins 3D et coins en arc",
        "Percursos 3D e cantos em arco",
        "三维扫掠路径与圆弧角",
        "3次元経路と円弧コーナー",
    ],
    [
        "Turn about a line of the sketch",
        "Revolución sobre una línea del croquis",
        "Rivoluzione attorno a una linea",
        "Rotation um eine Skizzenlinie",
        "Révolution autour d'une ligne",
        "Revolução em torno de uma linha",
        "绕草图直线旋转",
        "スケッチ線を軸に回転",
    ],
    [
        "Offset of arcs and associative patterns",
        "Desfase de arcos y patrones asociativos",
        "Offset di archi e serie associative",
        "Bogenversatz und assoziative Muster",
        "Décalage d'arcs et motifs associatifs",
        "Desvio de arcos e padrões associativos",
        "圆弧偏移与关联阵列",
        "円弧オフセットと連動パターン",
    ],
    [
        "More kinds of STEP surfaces",
        "Más superficies de STEP",
        "Altre superfici STEP",
        "Weitere STEP-Flächen",
        "Autres surfaces STEP",
        "Mais superfícies STEP",
        "更多 STEP 曲面类型",
        "STEP 曲面の追加対応",
    ],
    [
        "Colours of PLY, OFF and mapped items",
        "Colores de PLY, OFF y elementos mapeados",
        "Colori di PLY, OFF ed elementi mappati",
        "Farben von PLY, OFF und Abbildungen",
        "Couleurs PLY, OFF et éléments liés",
        "Cores de PLY, OFF e itens mapeados",
        "PLY、OFF 颜色与映射项",
        "PLY・OFF の色と参照",
    ],
    [
        "Editing lock and login window of the server",
        "Bloqueo de edición y ventana de acceso",
        "Blocco modifica e finestra di accesso",
        "Bearbeitungssperre und Anmeldefenster",
        "Verrou d'édition et fenêtre de connexion",
        "Bloqueio de edição e janela de entrada",
        "服务器编辑锁与登录窗口",
        "編集ロックとログイン画面",
    ],
    [
        "All ISO limits and sizes over 500 mm",
        "Todos los límites ISO y más de 500 mm",
        "Tutti i limiti ISO e oltre 500 mm",
        "Alle ISO-Grenzen und über 500 mm",
        "Toutes les limites ISO et plus de 500 mm",
        "Todos os limites ISO e acima de 500 mm",
        "全部 ISO 限值与超 500 mm",
        "全公差域と500 mm超",
    ],
    [
        "3MF extensions, ZIP64 and compressed STEP",
        "Extensiones 3MF, ZIP64 y STEP comprimido",
        "Estensioni 3MF, ZIP64 e STEP compresso",
        "3MF-Erweiterungen, ZIP64, STEPZ",
        "Extensions 3MF, ZIP64 et STEP compressé",
        "Extensões 3MF, ZIP64 e STEP comprimido",
        "3MF 扩展、ZIP64 与压缩 STEP",
        "3MF拡張・ZIP64・圧縮STEP",
    ],
    [
        "IGES and JT files",
        "Archivos IGES y JT",
        "File IGES e JT",
        "IGES- und JT-Dateien",
        "Fichiers IGES et JT",
        "Ficheiros IGES e JT",
        "IGES 与 JT 文件",
        "IGES・JT ファイル",
    ],
    [
        "Colours, widths and text of SVG drawings",
        "Colores, grosores y texto de SVG",
        "Colori, spessori e testo SVG",
        "Farben, Strichstärken, Text aus SVG",
        "Couleurs, épaisseurs et texte SVG",
        "Cores, espessuras e texto SVG",
        "SVG 颜色、线宽与文字",
        "SVG の色・線幅・文字",
    ],
    [
        "Exact inertia of prisms and free rotations",
        "Inercia exacta y giros libres",
        "Inerzia esatta e rotazioni libere",
        "Exakte Trägheit und freie Drehungen",
        "Inertie exacte et rotations libres",
        "Inércia exata e rotações livres",
        "精确惯量与任意旋转",
        "正確な慣性と任意回転",
    ],
    [
        "Round offset of a solid",
        "Desfase redondeado de un sólido",
        "Offset arrotondato di un solido",
        "Runder Körperversatz",
        "Décalage arrondi d'un solide",
        "Desvio arredondado de um sólido",
        "实体圆角偏置",
        "立体の丸めオフセット",
    ],
    [
        "Finger joints and kerf in flat faces",
        "Ensambles dentados y sangría en paneles",
        "Incastri e kerf nei pannelli",
        "Fingerzinken und Schnittfuge",
        "Assemblages à entailles et trait de coupe",
        "Encaixes dentados e fenda de corte",
        "指接榫与切缝补偿",
        "あられ組みと切り代",
    ],
    [
        "True shape of the board parts",
        "Forma real de los componentes",
        "Forma reale dei componenti",
        "Echte Form der Bauteile",
        "Forme réelle des composants",
        "Forma real dos componentes",
        "元件真实外形",
        "部品の実形状",
    ],
    [
        "Grid of variants edited in the window",
        "Rejilla de variantes editable",
        "Griglia di varianti modificabile",
        "Variantentabelle im Fenster bearbeiten",
        "Grille de variantes modifiable",
        "Grelha de variantes editável",
        "窗口内编辑变型表",
        "画面上のバリエーション表編集",
    ],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_with_spaces_stays_one_file_in_a_field_of_several_files() {
        let command = COMMANDS.iter().find(|c| c.id == "mesh-merge").unwrap();
        let files = command
            .args
            .iter()
            .position(|a| matches!(a.kind, Kind::Files))
            .unwrap();
        let mut values = blank(command);
        values[files] = "C:\\My parts\\a.stl\n  /home/user/other parts/b.stl  \n\n".to_owned();
        for (i, a) in command.args.iter().enumerate() {
            if a.required && i != files {
                values[i] = "out.stl".to_owned();
            }
        }
        let made = line(command, &values, "en", None).unwrap();
        for path in ["C:\\My parts\\a.stl", "/home/user/other parts/b.stl"] {
            assert!(made.args.iter().any(|a| a == path), "{:?}", made.args);
        }
    }

    #[test]
    fn a_form_that_names_a_file_of_the_suite_takes_its_password() {
        let (command, place) = COMMANDS
            .iter()
            .filter(|c| c.group != Group::Server)
            .filter(|c| c.args.iter().all(|a| a.kind != Kind::KeyPassword))
            .find_map(|c| {
                let place = c
                    .args
                    .iter()
                    .position(|a| matches!(a.kind, Kind::File(_)))?;
                Some((c, place))
            })
            .unwrap();
        let mut values = blank(command);
        assert!(!takes_branch_password(command, &values));
        values[place] = "box.eh3d".to_owned();
        assert!(takes_branch_password(command, &values));
        let line = with_branch_password(Line::default(), "a password of twelve");
        assert_eq!(line.args, ["--password-stdin"]);
        assert_eq!(line.key_password.as_deref(), Some("a password of twelve"));
        assert_eq!(with_branch_password(Line::default(), ""), Line::default());
    }

    #[test]
    fn every_command_of_the_help_has_its_form_and_no_form_is_of_a_command_that_is_not_there() {
        let help = include_str!("main.rs");
        let start = help.find("const HELP").unwrap_or(0);
        let named: Vec<&str> = help[start..]
            .lines()
            .take_while(|l| !l.starts_with("--open FILE"))
            .filter_map(|l| l.strip_prefix("  eh3d-phoenix-cad "))
            .filter_map(|l| l.split_whitespace().next())
            .filter(|w| !w.starts_with('[') && *w != "gui" && *w != "config")
            .collect();
        assert!(named.len() > 50, "{named:?}");
        for name in &named {
            assert!(
                COMMANDS.iter().any(|c| c.name == *name),
                "no form for {name}"
            );
        }
        for c in COMMANDS {
            assert!(named.contains(&c.name), "{} is not in the help", c.name);
            assert_eq!(
                COMMANDS.iter().filter(|x| x.id == c.id).count(),
                1,
                "{}",
                c.id
            );
            assert!(c.title.iter().all(|w| !w.is_empty()), "{}", c.id);
        }
        assert!(NOT_YET.iter().all(|w| w.iter().all(|s| !s.is_empty())));
        // what exists is not shown as missing
        for done in [
            "glTF with colours and materials",
            "Broken sections, welding and roughness symbols on the project sheets",
            "Posts that follow the board",
            "Curved faces of placed parts in STEP",
            "Section in a view and PDF in the drawings",
            "Union and difference of two meshes",
            "Encryption of a branch",
        ] {
            assert!(NOT_YET.iter().all(|w| w[0] != done), "{done}");
        }
    }

    #[test]
    fn a_line_has_what_was_filled_in_and_asks_for_what_is_missing() {
        let Some(c) = command("export") else {
            panic!("export");
        };
        let mut values = blank(c);
        assert_eq!(line(c, &values, "es", None), Err(0));
        values[0] = "box.phoenixproj".to_string();
        values[4] = "on".to_string();
        let made = line(c, &values, "es", Some("my.cfg"));
        let args = made.map(|l| l.args).unwrap_or_default();
        assert_eq!(
            args,
            [
                "export",
                "box.phoenixproj",
                "--format",
                "stl",
                "--overwrite",
                "--lang",
                "es",
                "--config",
                "my.cfg"
            ]
        );
        let Some(c) = command("server-list") else {
            panic!("server-list");
        };
        let mut values = blank(c);
        values[2] = "secret".to_string();
        let made = line(c, &values, "en", None).unwrap_or_default();
        assert_eq!(made.server_password.as_deref(), Some("secret"));
        assert!(!made.args.iter().any(|a| a.contains("secret")));
    }
}

/// The most bytes kept of each output (standard and error) of a command that the window runs; the
/// rest is read and dropped, so that the command does not stop on a full pipe.
pub const ANSWER_BYTES: usize = 800_000;
/// The longest a command that the window runs may take before it is stopped (10 minutes: a large
/// export or a transfer to a slow server fits well inside it).
pub const RUN_TIME_LIMIT: std::time::Duration = std::time::Duration::from_secs(600);
/// How long the output is waited for once the command has ended: a program that it started may
/// keep the pipe open.
const OUTPUT_GRACE: std::time::Duration = std::time::Duration::from_secs(2);
/// How often a running command is looked at.
const POLL: std::time::Duration = std::time::Duration::from_millis(20);

/// How a bounded run ended.
pub struct Ran {
    /// The exit code; `None` when the command was stopped or ended with no code.
    pub code: Option<i32>,
    /// Whether it was stopped for taking longer than the limit.
    pub timed_out: bool,
    /// The standard output, then the error output, each cut at the byte limit.
    pub output: Vec<u8>,
}

/// Reads a pipe to its end, keeping at most `keep` bytes, and sends what was kept.
fn drain(
    pipe: Option<impl std::io::Read + Send + 'static>,
    keep: usize,
) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        if let Some(mut pipe) = pipe {
            let mut buffer = [0u8; 8192];
            loop {
                match pipe.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => {
                        let room = keep.saturating_sub(kept.len());
                        kept.extend_from_slice(&buffer[..n.min(room)]);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        }
        // the caller may have stopped waiting
        drop(send.send(kept));
    });
    receive
}

/// Runs a command with `input` on its standard input, keeping at most `keep` bytes of each of its
/// outputs and stopping it after `limit`.
pub fn run_bounded(
    command: &mut std::process::Command,
    input: Option<&str>,
    keep: usize,
    limit: std::time::Duration,
) -> std::io::Result<Ran> {
    use std::io::Write as _;
    use std::process::Stdio;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let started = std::time::Instant::now();
    let mut child = command.spawn()?;
    let stdout = drain(child.stdout.take(), keep);
    let stderr = drain(child.stderr.take(), keep);
    if let Some(mut pipe) = child.stdin.take() {
        if let Some(line) = input {
            // a command that ends without reading it is not an error of the run
            drop(writeln!(pipe, "{line}"));
        }
    }
    let (status, timed_out) = loop {
        if let Some(status) = child.try_wait()? {
            break (status, false);
        }
        if started.elapsed() >= limit {
            // it may have just ended: then there is nothing to stop
            drop(child.kill());
            break (child.wait()?, true);
        }
        std::thread::sleep(POLL);
    };
    let mut output = stdout.recv_timeout(OUTPUT_GRACE).unwrap_or_default();
    output.extend(stderr.recv_timeout(OUTPUT_GRACE).unwrap_or_default());
    Ok(Ran {
        code: status.code().filter(|_| !timed_out),
        timed_out,
        output,
    })
}

#[cfg(test)]
mod run_tests {
    use super::*;
    use std::time::{Duration, Instant};

    const ROLE: &str = "EH3D_CAD_RUN_TEST_ROLE";

    /// The program the tests below start: this test program, told by a variable what to do.
    #[test]
    fn helper_of_the_bounded_run() {
        match std::env::var(ROLE).as_deref() {
            Ok("loud") => {
                for _ in 0..2000 {
                    println!("{}", "x".repeat(1000));
                }
            }
            Ok("slow") => std::thread::sleep(Duration::from_secs(120)),
            _ => {}
        }
    }

    fn helper(role: &str) -> std::process::Command {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args(["helper_of_the_bounded_run", "--nocapture"])
            .env(ROLE, role);
        command
    }

    #[test]
    fn only_the_first_bytes_of_a_loud_command_are_kept() {
        let ran = run_bounded(&mut helper("loud"), None, 1000, Duration::from_secs(60)).unwrap();
        assert!(!ran.timed_out);
        assert_eq!(ran.code, Some(0));
        assert!(ran.output.len() >= 1000 && ran.output.len() <= 2000);
    }

    #[test]
    fn a_command_over_its_time_is_stopped() {
        let started = Instant::now();
        let ran = run_bounded(
            &mut helper("slow"),
            Some("unused"),
            1000,
            Duration::from_millis(300),
        )
        .unwrap();
        assert!(ran.timed_out);
        assert_eq!(ran.code, None);
        assert!(started.elapsed() < Duration::from_secs(60));
    }

    #[test]
    fn the_spaces_of_a_password_are_kept() {
        let (command, at) = COMMANDS
            .iter()
            .find_map(|c| {
                c.args
                    .iter()
                    .position(|a| matches!(a.kind, Kind::ServerPassword))
                    .map(|at| (c, at))
            })
            .unwrap();
        let mut values = vec!["x".to_string(); command.args.len()];
        values[at] = " a b ".to_string();
        let filled = line(command, &values, "en", None).unwrap();
        assert_eq!(filled.server_password.as_deref(), Some(" a b "));
    }
}
