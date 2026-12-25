# Guía de pruebas manuales — importar arrastrando y soltando

Carpetas y zips ya generados en esta misma ubicación, listos para arrastrar
tal cual sobre la ventana de Longbox. Nada de esto toca tu biblioteca real
ni la base de datos: solo arrastra estas carpetas/zips de prueba sobre la
pantalla de **Biblioteca**.

Si rompes/mezclas algo probando, vuelve a ejecutar `python3 _generar.py`
desde esta carpeta y te regenera los 5 casos desde cero.

## Antes de empezar

1. Ve a **Ajustes → Biblioteca** y añade una carpeta vacía nueva como
   destino de pruebas (por ejemplo `C:\LongboxPruebas`), **distinta** de tu
   biblioteca real.
2. Ve a la pantalla de **Biblioteca** (el arrastrar y soltar solo funciona
   ahí).
3. Para cada caso: arrastra la carpeta o el archivo indicado desde el
   explorador de Windows a la ventana.

## Qué esperar siempre

- Si solo tienes una carpeta configurada, no pregunta dónde importar. Con
  varias, pregunta primero en cuál.
- Siempre pregunta "¿Empaquetar en PDF o dejar las imágenes sueltas?",
  aunque lo soltado no tenga ninguna imagen (ahí da igual lo que elijas).
- Tras confirmar, navega sola a la pantalla de confirmación habitual
  ("Añadir biblioteca"), ya escaneada.
- Tras importar, comprueba en el explorador que en destino no queda ningún
  `.zip` suelto.

---

## 01 — Carpeta con PDF directo (básico, sin zip)

`01-carpeta-con-pdf/Dr. Stone/` — 2 PDFs reales, nada que extraer.

Arrastra la carpeta **`Dr. Stone`**.

**Esperado:** confirmación con la serie "Dr. Stone" y 2 tomos, ambos PDF
abribles de verdad (ábrelos en el lector para comprobarlo).

## 02 — Carpeta con un zip dentro, y ese zip trae un PDF ya empaquetado

`02-carpeta-con-zip-de-pdf/Oyasumi Punpun/Tomo 1.zip` — el zip NO trae
imágenes sueltas, trae directamente un `Tomo 1.pdf` ya hecho dentro.

Arrastra la carpeta **`Oyasumi Punpun`**.

**Esperado:** se extrae el zip, el PDF queda tal cual (no pasa por
empaquetado de imágenes porque no hay imágenes), el `.zip` desaparece.

## 03 — Carpeta de carpetas: cada una con su zip, cada zip un formato distinto

`03-carpeta-de-carpetas-con-zip/Vagabond/` — 3 subcarpetas, cada una con
su propio zip:
- `Tomo 1/Tomo 1.zip` → dentro trae un **PDF** ya empaquetado.
- `Tomo 2/Tomo 2.zip` → dentro trae un **`.cbz`** ya empaquetado (formato
  final típico, igual que el PDF: no se toca, no se desempaqueta).
- `Tomo 3/Tomo 3.zip` → dentro trae **fotos sueltas de 5 tipos distintos**
  (`.jpg`, `.png`, `.gif`, `.webp`, `.bmp`) para que se empaqueten en 1 PDF.

Arrastra la carpeta **`Vagabond`**. Elige "Empaquetar en PDF".

**Esperado:** confirmación con 3 tomos: el del PDF, el del `.cbz`, y el PDF
generado a partir de las 5 fotos (ábrelo y comprueba que las 5 páginas se
ven bien, incluida la del `.webp` y la del `.bmp`). Cero `.zip` sobrantes.

## 04 — Lo mismo que el caso 03, pero envuelto en un .zip exterior

`04-zip-de-todo-lo-anterior/Vagabond.zip` — mismo contenido exacto que el
caso 03 (3 subcarpetas, 3 zips, 3 formatos), pero todo metido dentro de
**un .zip exterior**.

Arrastra el **archivo `Vagabond.zip`** directamente (no hay carpeta
contenedora: se suelta el `.zip` tal cual).

**Esperado:** mismo resultado que el caso 03 (3 tomos: pdf, cbz, pdf de
fotos), confirmando que la extracción recursiva funciona igual venga de una
carpeta o de un zip suelto como punto de partida.

## 05 — Orden de tomos y de páginas (sin relleno de ceros)

`05-orden-tomos-y-paginas/` tiene dos subcasos, numerados 1 a 12 sin ceros
de relleno (`Tomo 1`, `Tomo 2`, ... `Tomo 10`, `Tomo 11`, `Tomo 12`), para
comprobar que no se ordena como texto plano (que daría 1, 10, 11, 12, 2, 3...).

- **05a-orden-de-tomos**: carpeta `Kingdom` con 12 PDFs ya empaquetados
  (`Tomo 1.pdf` .. `Tomo 12.pdf`). Arrástrala.
  **Esperado:** en la pantalla de confirmación (y luego en la biblioteca),
  los 12 tomos aparecen en orden 1, 2, 3... 10, 11, 12.

- **05b-orden-de-paginas**: carpeta `Kingdom - sin empaquetar` con 12 fotos
  sueltas (`pagina 1.jpg` .. `pagina 12.jpg`). Arrástrala y elige
  "Empaquetar en PDF".
  **Esperado:** el PDF resultante tiene las 12 páginas en orden correcto
  (cada página lleva escrito su número: comprueba hojeándolo en el lector
  que no salen desordenadas).

---

Con estos 5 casos importados en tu carpeta de pruebas, ya tienes material
variado (series con varios tomos, formatos mixtos, nombres sin padding)
para seguir probando a mano cosas de Ajustes: renombrar serie, mover un
tomo a otra serie, cambiar portada, borrar, reescanear, etc.

## Casos que no se pueden preparar aquí

- **Varias carpetas raíz configuradas**: añade temporalmente una segunda
  carpeta en Ajustes → Biblioteca antes de arrastrar cualquier caso, para
  comprobar que aparece primero el selector "¿en cuál importar?".
- **Un `.rar`/`.cbr` real**: no hay forma de generar aquí un `.rar` válido
  (hace falta WinRAR o 7-Zip con soporte RAR). Si tienes algún cómic
  descargado de verdad en `.rar`, pruébalo con el mismo patrón del caso 02
  o 03 y avisa si algo falla.
