<!-- =============================================================================
EH3D-PHOENIX-CAD
Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
GPL-3.0-or-later - see LICENSE
============================================================================= -->

<p align="center">
  <img src="images/EH3D_PHOENIX_CAD_BANNER.svg" alt="EH3D-PHOENIX-CAD banner" width="100%">
</p>

# <img src="images/brand/icon-64.png" alt="" width="40" height="40" align="absmiddle"> EH3D-PHOENIX-CAD
<p align="center"><a href="README.md">🇺🇸 English</a> | 🇪🇸 <b>Español</b> | <a href="README_fra.md">🇫🇷 Français</a> | <a href="README_ita.md">🇮🇹 Italiano</a> | <a href="README_deu.md">🇩🇪 Deutsch</a> | <a href="README_zho.md">🇨🇳 中文</a> | <a href="README_jpn.md">🇯🇵 日本語</a> | <a href="README_por.md">🇵🇹 Português</a></p>

### EH3D-PHOENIX-CAD: planificado como un CAD mecánico paramétrico centrado en el diseño de cajas, chasis y disipadores térmicos. Existe un primer modelo de cajas como biblioteca con una ventana que nunca se ha abierto en una pantalla; no se ha ejecutado nada en una máquina.

<p align="center">
  <img src="https://img.shields.io/badge/License-GPL%203.0--or--later-blue.svg" alt="GPL 3.0 or later">
  <img src="https://img.shields.io/badge/Stack-Rust%20%2B%20Markdown%20%2B%20Python-blue.svg" alt="Rust, Markdown and Python">
  <img src="https://img.shields.io/badge/Languages-8-00E5FF.svg" alt="Languages">
  <img src="https://img.shields.io/badge/Tests-2428-2EA043.svg" alt="Tests">
  <img src="https://img.shields.io/badge/Version-0.2.7-0f6cbd.svg" alt="Version">
  <img src="https://img.shields.io/badge/Maturity-scaffolding-FFB020.svg" alt="Maturity">
</p>

---

**Comprobación de honestidad - lo que se ejecuta hoy:** una biblioteca de Rust con una caja paramétrica: longitudes en nanómetros enteros con su propio rango, agujeros en las caras (redondos, avellanados, cajeados, rectangulares y ovalados), aristas redondeadas y achaflanadas, parámetros que son fórmulas con unidades sobre variables, constantes y otros parámetros (fracciones exactas, desbordamiento comprobado), operaciones de cambio estructuradas que informan de los conflictos y dejan el modelo intacto, postes bajo los agujeros de montaje de una placa con una tapa atornillada a ellos, la receta de la caja guardada en el dominio mecánico del archivo de proyecto, un script al estilo OpenSCAD y una comprobación de encaje contra la envolvente de una placa. Una ventana (egui, con `--features gui`) muestra el árbol del modelo, las propiedades de cada elemento, una vista 3D y una planta (donde se arrastran agujeros y postes con el ratón y se miden distancias y ángulos; el script, el archivo STEP y el informe de ajuste se escriben en un archivo desde un menú, nunca sobre un archivo que existe salvo que se marque la casilla para ello; un menú Informes muestra el plan de corte, la tabla de agujeros, la holgura entre piezas, las posiciones, la masa y el centro de masa y el dibujo de un croquis como texto en los ocho idiomas), y un comando `check` lee un proyecto e imprime sus medidas, su encaje y el estado de cada paso; la lógica de la ventana se prueba sin pantalla. Tiene 2428 pruebas propias y pasan en un ordenador. Solo se ha probado con modelos hechos por sus propias pruebas; la ventana nunca se ha abierto en una pantalla y no se ha ejecutado nada en una máquina, y el archivo STEP que escribe solo lo ha leído este programa, y el croquis 2D (geometría, restricciones, un solucionador y una ventana para dibujarlo y acotarlo), que se guarda en el archivo de proyecto y cuyos contornos cerrados se pueden extruir desde una cara o vaciar en ella como pasos de la receta, solo se ha probado con croquis hechos por sus propias pruebas y su ventana todavía no se ha abierto en una pantalla, mientras que los patrones de agujeros y postes y las aletas de refrigeración (con una estimación sencilla del calor que ceden al aire en calma, comparada con ninguna medición) existen pero solo se han probado con modelos hechos por sus propias pruebas, y lo mismo ocurre con las piezas de un catálogo (perfiles cortados a una longitud, tornillos y escuadras leídos de archivos de biblioteca y colocados en el modelo, con una lista de materiales, una lista de corte y el volumen y la masa según la densidad de cada material; la biblioteca de los ejemplos es inventada), y lo mismo ocurre con los ensamblajes simples de esas piezas (una pieza colocada contra otra a lo largo de un eje con una separación, una alineación o un apilado, y una comprobación de qué piezas comparten volumen con las formas exactas de perfiles, escuadras y tornillos, permitiendo un tornillo a través del agujero de una escuadra; los dos ensamblajes de ejemplo son inventados). El sólido del modelo se puede escribir como archivo STL (binario o de texto, con la superficie cerrada comprobada contra el volumen exacto; algunas formas se rechazan) y la planta, el alzado y el perfil como dibujos DXF y SVG, desde el menú Exportar o con la orden `export`; ninguno de estos archivos se ha abierto en un programa de corte, de CAD ni de dibujo. Los archivos STEP de sólidos hechos de caras planas, cilindros, conos y esferas se pueden leer (el perfil de un boceto elevado a prisma se escribe como uno), la masa y la inercia de lo leído se calculan a partir de sus triángulos, y un dibujo DXF de la caja puede llevar la hoja de un tamaño de papel a una escala normalizada; ningún programa de CAD ha abierto estos archivos. Desde la línea de órdenes se puede comprobar una malla para imprimirla (envolventes, género, aristas abiertas, superficies del revés, radios de giro), soldarla y darle la vuelta; se pueden convertir valores y ángulos (pulgadas en fracciones, grados-minutos-segundos), listar círculos de agujeros, repartir el coste de una lista con un impuesto, medir puntos, comparar la configuración con los valores por defecto, resumir croquis y empezar proyectos nuevos desde plantillas; nada de esto se ha probado en una máquina. Se pueden leer y escribir archivos de otros programas (paquetes 3MF comprimidos, STL tolerante, PLY, OFF, caras DXF, STEP facetado y dibujos SVG), convertir, escalar, girar, reflejar y repetir sólidos en patrones, cortarlos con un plano o una caja y seccionarlos, y calcular límites y ajustes ISO 286 desde una tabla cotejada con tablas publicadas por fabricantes (no con el texto de la norma); nada de esto se ha probado con archivos de otros programas ni en una máquina. El historial de un diseño es un grafo de dependencias (parámetros con fórmulas y unidades, operaciones con cajas alineadas con los ejes y booleanas exactas, una reconstrucción que solo hace lo que toca una edición, un error con código para cada nodo y el comando `history-check`), el motor numérico del solucionador de croquis es un crate propio, y la ventana se organiza con el marco de paneles de la suite (paneles que se pueden quitar, poner, mover, flotar y plegar, espacios de trabajo y una barra de menús); solo se ha probado con historiales hechos por sus propios tests y la ventana nunca se ha abierto en una pantalla. Las hojas de plano 2D (vistas de los sólidos del historial con aristas visibles y ocultas, cotas ligadas por identificadores a los nodos del historial y a los croquis que siguen una edición y señalan las huérfanas, capas, globos ligados a la lista de materiales derivada del historial con números de elemento que no cambian, secciones con rayado y detalles, tolerancias ISO 286, cotas en cadena y ordenadas, una tabla de revisiones, un cajetín, vistas rotas, notas con línea de referencia, atributos libres de las piezas, archivos SVG, PDF y DXF, los comandos `drawing-check` y `drawing-export` y un panel de la ventana) solo se han probado con sólidos y croquis hechos por sus propios tests, y ningún archivo se ha abierto en un programa de dibujo. Un proyecto puede vivir además en la rama `cad` de un único archivo `.eh3d` de la suite, donde cada programa guarda su propia rama: este programa hace una caja alrededor de la placa que describe la rama `pcb`, avisa cuando la placa ha cambiado, mueve los postes con sus agujeros, comprueba que las huellas de los componentes caben, abre los huecos de los conectores y devuelve el STL, las caras planas y los postes; lo completan los selectores sobre los nombres estables y una tabla de los parámetros frente a sus límites. El programa de placas escribe esa descripción, pero aquí todavía no se ha leído ninguna escrita por él: solo se ha probado con placas inventadas por las pruebas. El menú Archivo de la ventana abre, guarda y lista las ramas de ese archivo, conserva el original de una importación y toma la placa para la caja, y la orden `sketch-check` señala lo que está mal o casi bien en un archivo de croquis; nada de esto se ha visto en una pantalla ni se ha probado en un diseño real. Un proyecto puede guardar variantes (valores con nombre de sus variables) que se aplican, se comprueban y se exportan en un archivo cada una, una cota de un croquis puede ser de referencia (se lee y no fija nada), y la ventana edita el título y la descripción de un proyecto `.eh3d` y comprueba las firmas de sus ramas con claves públicas de confianza; esto solo lo han probado las pruebas y las ventanas nuevas no se han visto en pantalla. Una variante también puede desactivar y activar pasos, una variable puede seguir una cota de referencia de un boceto y las variantes se escriben y se leen como una tabla, con sus cifras; esto también lo han probado solo las pruebas. El archivo STEP contiene el modelo entero: las extrusiones, los vaciados y las aletas como parte de la caja, y las piezas colocadas y los cuerpos de revolución y de barrido con sus caras exactas (lo que no se puede escribir así, como un círculo de revolución que toca el eje, como sólidos de caras planas; una esfera barrida por parte de una vuelta se vuelve a leer, y los colores de los archivos STL binarios y DXF se muestran); ningún programa de CAD lo ha abierto. También intercambia archivos con otros programas: un dibujo DXF con elipses, splines y bloques se lee como boceto, los sólidos se leen y escriben en glTF binario, los archivos de placa IDF 3.0 se leen como placa y se vuelven a escribir, y `mesh-draft-check` dice si un sólido se desmoldea con un molde de dos mitades. Todo ello solo lo han probado las pruebas, con archivos hechos por el propio programa o escritos a mano. La ventana del croquis tiene herramientas de elipse, spline y línea tangente, y una extrusión o una cajera puede tomar solo algunos contornos de un croquis; nada de ello se ha visto en una pantalla.

---

> **Estado de seguridad (safety) y de seguridad informática:** este repositorio está en sus primeros pasos y no es un sistema de seguridad (safety). Nada de lo escrito aquí sustituye los límites, los enclavamientos y la parada de emergencia de la máquina y de su controlador.

## 📋 De un vistazo

| | |
|---|---|
| Versión | `0.2.7` |
| Madurez | Andamiaje |
| Pruebas | 2428 |
| Pila tecnológica | Rust, Markdown, Python 3.10+ |
| En hardware real | Aún no se ha ejecutado en hardware |

**Ir a:** [Resumen](#-resumen) · [Arquitectura](#-arquitectura) · [Inicio rápido](#-inicio-rápido) · [Pruebas](#-pruebas) · [Estructura del repositorio](#-estructura-del-repositorio) · [Proyectos relacionados](#-proyectos-relacionados)

## 🚦 Estado del proyecto

Cada línea es una parte de este repositorio y la luz dice hasta dónde llega hoy. Se escribe con lo que el repositorio puede demostrar (pruebas, compilaciones, ejecuciones), no con lo previsto.

🟢 Hecho y verificado · 🟡 Funciona, con límites conocidos · 🟠 Hecho a medias o sin verificar · 🔴 Sin hacer o sin funcionar

| Área | Estado | Qué significa aquí |
|---|---|---|
| Comprobaciones del repositorio | 🟡 | La comprobación del repositorio, la de las imágenes y las 4 pruebas de la base se ejecutan en el CI y pasan. |
| Pruebas | 🟡 | Las 2428 pruebas de la biblioteca de Rust y las 4 de la base pasan en un ordenador. Solo usan modelos hechos por las propias pruebas. |
| Hardware real | 🟠 | No se ha ejecutado en ninguna máquina ni placa: nada de aquí se ha probado en hardware. |
| Función planificada | 🟠 | Hecho en parte: existen una caja paramétrica con agujeros, postes y una tapa atornillada, un script al estilo OpenSCAD, una comprobación de encaje y la receta de la caja en el archivo de proyecto, y hay un primer escritor de STEP cuyos archivos solo ha leído este programa; existe un croquis 2D con restricciones, un solucionador y una ventana para dibujarlo, que se guarda en el archivo de proyecto y se puede extruir desde una cara o vaciar en ella, pero su ventana todavía no se ha abierto en una pantalla; existen patrones de agujeros y postes y aletas de refrigeración con una estimación de su calor, probados solo con modelos hechos por las pruebas; existen las piezas de un catálogo (perfiles, tornillos y escuadras de archivos de biblioteca) colocadas en el modelo con lista de materiales y la masa de cada material, probadas solo con piezas inventadas; existen ensamblajes simples de esas piezas (una pieza colocada contra otra a lo largo de un eje y una comprobación de qué piezas comparten volumen), probados solo con piezas inventadas. Existen hojas de plano 2D con vistas, cotas que siguen al modelo, capas y globos ligados a la lista, probadas solo con sólidos hechos por las pruebas. |
| Requisitos | 🟠 | 45 requisitos están en prototipo (de FCAD-001 a FCAD-045, véase docs/REQUIREMENTS.md) y ninguno está validado. |

## 🎯 Resumen

* **Planificado:** EH3D-PHOENIX-CAD quiere ser un CAD mecánico paramétrico centrado en el diseño de cajas, chasis y disipadores, como una biblioteca con ventana, con una interfaz de línea de comandos y, cuando proceda, un tipo de tarea del servidor. La biblioteca existe con una primera caja paramétrica, una ventana que muestra su árbol, sus propiedades, una vista 3D y una planta, donde se arrastran agujeros y postes con el ratón y se miden distancias y ángulos (todavía sin abrir en una pantalla) y un comando `check`; la tarea del servidor todavía no existe, las aletas de refrigeración (con una estimación de su calor) no están en el archivo STEP, y el archivo STEP solo lo ha leído este programa.
* **Adjuntos del proyecto:** la ventana tiene el panel «Adjuntos» de la suite (Ver, o *Archivo > Proyecto de la suite*): las hojas de datos, manuales y demás archivos del proyecto `.eh3d` se listan, se adjuntan (un archivo o solo un enlace), se ligan a una pieza, se extraen y se quitan tras una pregunta, y se ven junto a la lista; los programas, scripts y tipos desconocidos preguntan antes de salir del proyecto, no se descarga nada y los paquetes llevan la biblioteca de PDF (PDFium) con sus licencias. Solo se ha probado con tests, nunca en una pantalla.
* **Archivos de otros programas vistos dentro:** un adjunto 3D o DXF plano del proyecto, el original que guardó una importación o cualquier archivo del disco (*Archivo > Ver un archivo 3D o DXF*, `--viewer ARCHIVO`) se muestra como sólido sombreado o como sus líneas, con su tamaño, su volumen si es cerrado, si cabe dentro de la caja, vistas rectas y la distancia entre dos vértices. No se escribe nada; los límites son la sección `[model_view]`. La superficie se puede suavizar entre sus aristas vivas y, al cortarla para ver dentro, cerrarse con una cara rayada de la que se da el área. El corte puede inclinarse respecto a su eje, y la sección se mide (ancho, alto, contorno, área y distancias sobre ella).
* **Firmar el proyecto de la suite:** *Proyecto de la suite > Firmar el proyecto de la suite* y las órdenes `eh3d-keygen` y `eh3d-sign` firman la rama `cad` o todo el proyecto con un archivo de clave secreta Ed25519 que solo se lee; antes de que la ventana escriba algo que quitaría una firma, pregunta (Intro y Escape no escriben nada); las órdenes no preguntan, dicen que se ha quitado. El archivo de clave puede llevar contraseña (la ventana crea así las claves nuevas y ofrece proteger una antigua; una contraseña nueva tiene al menos 12 caracteres, y una clave que ya tenga una más corta se sigue abriendo), solo se recuerda la ruta de la clave y una firma de otra clave solo se sustituye si se acepta.
* **Cifrar una rama:** las órdenes `eh3d-encrypt` y `eh3d-decrypt` (también en la ventana, con una casilla de contraseña) ponen la rama `cad` o `docs/cad` del proyecto de la suite bajo una contraseña de al menos 12 caracteres y la vuelven a escribir en claro. La ventana abre un archivo con una rama cifrada pidiendo su contraseña, que guarda en memoria solo mientras el proyecto está abierto (nunca en un archivo, un registro o los ajustes) y borra al cerrarlo, y al guardar la rama se escribe cifrada otra vez; las demás órdenes leen y guardan una rama cifrada con `--password-stdin` (las del servidor no); los nombres y tamaños de sus archivos siguen visibles y una contraseña olvidada no se puede recuperar. El cifrado no ha tenido una revisión independiente.
* **Proyectos con historial de operaciones:** la ventana edita la caja de un proyecto que lo tiene y lo guarda sin tocar el historial; un historial de una versión más nueva o dañado abre el proyecto de solo lectura y dice por qué.
* **No se escribe encima de un proyecto que otro programa ha guardado:** la ventana guarda una marca de lo que abrió o guardó; si otro programa escribió entretanto el archivo `.eh3d`, no escribe nada y ofrece volver a leerlo o guardar con otro nombre.
* **Copias de recuperación del trabajo sin guardar:** cada 5 minutos (`autosave.minutes`, 0 lo apaga) la ventana escribe una copia junto al dibujo, nunca sobre él, y la ofrece la próxima vez si es más reciente; al guardar o descartar se borra. La copia de un fichero `.eh3d` cifrado también va cifrada. Un dibujo sin nombre se copia en la carpeta de ajustes del usuario. Solo probado por las pruebas, nunca en una pantalla.

## 🧩 Papel en EH3D

EH3D-PHOENIX-CAD forma parte de la familia PHOENIX de la EH3D Fabrication Suite. Lo que hará, lo que todavía no hará, sus requisitos y sus relaciones con otros repositorios están escritos en la carpeta `docs/`.

<p align="center">
  <img src="images/screens/es/phoenix-cad-01-box.png" alt="EH3D-PHOENIX-CAD window" width="49%">
  <img src="images/screens/es/phoenix-cad-02-sketch.png" alt="EH3D-PHOENIX-CAD sketch" width="49%">
  <img src="images/screens/es/phoenix-cad-03-view.png" alt="EH3D-PHOENIX-CAD view of a 3D file cut open" width="49%">
  <img src="images/screens/es/phoenix-cad-04-signature.png" alt="EH3D-PHOENIX-CAD signing the suite project" width="49%">
</p>

## 🏛️ Arquitectura

<p align="center">
  <img src="images/architecture.svg" alt="Arquitectura de EH3D-PHOENIX-CAD: quién lo usa, qué contiene y de qué depende" width="100%">
</p>

Cómo encajan las partes de este repositorio: quién lo usa, qué contiene y de qué depende. La imagen se dibuja desde `docs/architecture.json` y se comprueba contra el código.

## 🚀 Inicio rápido

Necesitas Python 3.10 o posterior; no hay nada que instalar.

```bash
python -I tools/ci_validate.py
python -I tools/make_architecture.py --check
python -I tools/make_structure.py --check --readmes
python -I -m unittest discover -s tools -p "test_*.py"
```

Para probar el programa (necesita Rust; la ventana necesita `--features gui`):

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

En la ventana, una sección `[key]` del archivo de ajustes (`--config`, o `settings-phoenix-cad.cfg` en la carpeta del usuario) cambia las teclas de las entradas de los menús, por ejemplo `tools.variants = Ctrl+K` o `none`; una línea que tome la tecla de otra entrada, que se pueda escribir en un cuadro de texto o que use Escape, Intro, Supr, Retroceso o Ctrl+A se rechaza y la barra de estado dice por qué. Un proyecto normal o un archivo de boceto que otro programa haya cambiado no se sobrescribe sin un segundo guardado. **Herramientas > Avisarme de versiones nuevas** (apagado hasta que lo active) pregunta a GitHub como mucho una vez al día por la última release y comprueba su registro firmado; no descarga ni instala nada y no envía nada sobre usted ni sobre sus archivos.

## 🧪 Pruebas

La biblioteca de Rust tiene 2428 pruebas (`cargo test`) y la base tiene 4 (`python -I -m unittest discover -s tools -p "test_*.py"`); todas pasan en un ordenador. El CI ejecuta la comprobación del repositorio, la de las imágenes, las pruebas de la base y, para el código de Rust, la comprobación de formato, clippy con advertencias como errores y las pruebas en Linux y Windows, y además revisa la ventana con clippy (`--features gui`). La cifra anterior cuenta también los ejemplos de la documentación, y el CI falla cuando los README dicen otra.

## 🏗️ Compilación y publicación

La versión vive en el archivo `VERSION` y en `eh3d.project.json`, y cada versión tiene su entrada en [CHANGELOG.md](CHANGELOG.md). El programa se compila con `cargo build --release` (la ventana con `--features gui`); las versiones se publican en GitHub.

## 📂 Estructura del repositorio

<p align="center">
  <img src="images/repository-structure.svg" alt="Estructura del repositorio EH3D-PHOENIX-CAD" width="100%">
</p>

<details>
<summary>Versión en texto del árbol</summary>

```text
EH3D-PHOENIX-CAD/
├── docs/
│   ├── architecture.json structure.json         los datos de las dos imágenes
│   ├── SCOPE.md REQUIREMENTS.md                 lo planificado y sus requisitos
│   ├── DEPENDENCIES.md THREAT_MODEL.md          relaciones con otros repositorios y modelo de amenazas
│   ├── DECISIONS.md STATUS.md                   decisiones que se aplican aquí y estado honesto
│   ├── NOT_YET.md RULES.md                      ideas para más adelante y reglas para escribir código
│   ├── ERROR_CODES.md                           los códigos de diagnóstico PHOENIX-<ÁREA>-<NNN>
│   ├── EXPRESSIONS.md                           el lenguaje de las fórmulas de los parámetros
│   ├── PROJECT_DOMAIN.md                        la receta de la caja en el archivo de proyecto
│   ├── SKETCH.md                                el croquis 2D: restricciones, solucionador, archivo de proyecto y extrusiones
│   ├── HISTORY.md                               el historial como grafo, los sólidos de prismas y el crate del solucionador
│   ├── DRAWING.md                               las hojas de plano: vistas, cotas, globos y capas
│   ├── CATALOG.md                               el catálogo de piezas: bibliotecas, lista de materiales y de corte
│   ├── ASSEMBLY.md                              ensamblajes simples: restricciones e interferencias
│   ├── BOARD_INTERCHANGE.md                     la placa y la caja en un archivo .eh3d
│   ├── EXPORT.md                                las exportaciones: sólido STL, dibujos DXF y SVG
│   └── adr/                                     los registros de decisiones aceptadas
├── Cargo.toml Cargo.lock                        el espacio de trabajo de Rust y sus dependencias fijadas
├── rust-toolchain.toml                          la toolchain de Rust fijada
├── crates/                                      modelo: caja, piezas, croquis, historial, solucionador, script, ventana
├── AGENTS.md                                    reglas para quien cambia el repositorio
├── tools/                                       la comprobación del repositorio, sus pruebas y las herramientas de las imágenes
├── images/                                      banner y las imágenes de Arquitectura y Estructura del repositorio
├── .github/                                     flujos de CI y del panel, plantillas de issues y pull requests
├── eh3d.project.json                            manifiesto: versión, rol, madurez y comando de compilación
├── VERSION                                      la versión del repositorio
├── CHANGELOG.md                                 qué cambió en cada versión
├── SECURITY.md SUPPORT.md                       cómo informar de una vulnerabilidad y dónde preguntar
└── CONTRIBUTING.md CODE_OF_CONDUCT.md LICENSE   cómo contribuir, el código de conducta y la licencia
```

</details>

## 🗺️ Hoja de ruta y límites conocidos

**Límites conocidos hoy**

* Código inicial: el modelo de una caja con sus croquis, extrusiones y vaciados, probado con modelos hechos por sus propias pruebas; no se ha ejecutado nada en una máquina y ningún requisito está validado.

**Siguiente**

* Hacer que la herramienta de placas lea y escriba el dominio mecánico del formato de proyecto, abrir el archivo STEP en un programa de CAD y después ampliar los ensamblajes más allá de las restricciones a lo largo de un eje y comparar la estimación de las aletas de refrigeración con una medición, cada uno con sus pruebas.

## 🌍 Idiomas

El README y los textos existen en inglés, español, francés, italiano, alemán, chino, japonés y portugués de Portugal.

## 🔗 Proyectos relacionados

* [EH3D-DOCS](https://github.com/JuanenRac/EH3D-DOCS): el mapa de la suite, su arquitectura, las convenciones y las comprobaciones compartidas
* [EH3D-COMMON](https://github.com/JuanenRac/EH3D-COMMON): la identidad de objeto (UUID v7) que usan los agujeros; más adelante el contenedor de proyecto y la crate de diagnóstico
* [EH3D-CORE-LIBS](https://github.com/JuanenRac/EH3D-CORE-LIBS): la geometría 2D cuyo desplazamiento compensa el radio de una herramienta en el dibujo de un croquis
* Relaciones planificadas, aún sin construir (EH3D-PHOENIX-PCB, EH3D-THERMAL-LAB): véase [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md)

## 📚 Documentación

* [Las convenciones de la suite](https://github.com/JuanenRac/EH3D-DOCS/blob/main/docs/CONVENTIONS.md)
* [Registro de cambios](CHANGELOG.md)
* [Alcance, requisitos, dependencias, modelo de amenazas y decisiones](docs/SCOPE.md)
* [El enlace con el servidor EH3D: proyectos e informes guardados en él](docs/SERVER.md)
* [La placa y la caja en un proyecto de la suite (`.eh3d`)](docs/BOARD_INTERCHANGE.md)

## 🤝 Contribuir y comunidad

* Antes de una pull request ejecuta `python -I tools/ci_validate.py` y las pruebas de la base: todo debe pasar. Consulta [CONTRIBUTING.md](CONTRIBUTING.md) y el [código de conducta](CODE_OF_CONDUCT.md).
* El README existe en ocho idiomas: un cambio en el texto se hace en los ocho archivos, y las dos imágenes se dibujan a partir de `docs/architecture.json` y `docs/structure.json` con `tools/make_architecture.py` y `tools/make_structure.py`.
* Informa de una vulnerabilidad en privado: [SECURITY.md](SECURITY.md). Preguntas, ideas e informes: electrohobby3d@gmail.com ([SUPPORT.md](SUPPORT.md)).

## 👤 AUTOR

**JuanenRac (Electro Hobby 3D)** · electrohobby3d@gmail.com

## 📜 LICENCIA

Software: GPL-3.0-or-later. Véase [LICENSE](LICENSE). Los diseños de hardware de la suite usan CERN OHL-S.
