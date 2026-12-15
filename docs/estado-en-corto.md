# Leer el «Estado en corto» de cada sistema

Estado: **construida** en DevHQ 0.2.8 (aprobada el 15 dic 2026 tal cual: 14 días; la pausa, solo como
texto de la página). La regla de [docs/vision.md](vision.md) «Contexto para agentes» y la
[especificación](especificacion.md) («Repositorios en GitHub», «Trabajo pendiente», «Copias locales»,
«Puerta para agentes») se reescribieron en el mismo cambio; «Al construirla» dice en qué se apartó. Los sistemas de los ejemplos son inventados.

## El problema

Se probó tres veces, con un ecosistema real de seis aplicaciones (los datos no se copian aquí), qué
entiende un agente que nunca habló con la persona si entra solo por la puerta de DevHQ y lee GitHub
con permisos de solo lectura. Le hicimos ocho preguntas de centro de control: qué te toca hoy, qué
espera a un agente, qué está bloqueado, qué decisiones siguen abiertas, qué cambió, qué está en pausa,
qué versión hay instalada frente a la última y qué está en rojo.

- **Solo con DevHQ** contestó bien qué hay, en qué commit está cada copia, qué hay instalado y qué pull
  requests siguen abiertos. No supo por qué, qué sigue ni qué bloquea nada.
- **Con DevHQ y las páginas de estado de cada repositorio**, a las que DevHQ apunta con una
  referencia de documentación, contestó las ocho preguntas. Pero cerca del 80 % salió de esas
  páginas y de GitHub, no de DevHQ.
- **Con una sección común en todas las páginas** («Estado en corto», con los mismos títulos en cada
  repositorio), las preguntas de qué te toca, qué espera, qué bloquea, qué decisiones siguen abiertas
  y qué está en pausa salieron casi enteras de esa sección. DevHQ aportó versiones, commits sin
  publicar y ramas.

Lo que DevHQ hizo mal en las tres pruebas:

1. **Lecturas viejas.** Las lecturas tenían dos días, y el agente no podía pedir otras: la puerta en
   `read` no lee. Por eso dio por olvidado un pull request que se había fusionado esa misma mañana. En
   la tercera prueba la ventana estaba abierta y las lecturas seguían siendo viejas. Falta saber por
   qué (ver «Antes de construir»).
2. **Una falsa alarma.** «Commits sin publicar» contaba los commits de ramas locales que ya se
   fusionaron por squash y cuya rama remota se borró. Son ciertos (esos commits no están en ningún
   remoto), pero su contenido ya está en la rama principal, y el agente los tomó por trabajo en
   riesgo.
3. **Ciego al porqué.** Lo que más necesita un agente (qué sigue, qué bloquea, qué decidir) vive en la
   página de estado de cada repositorio. DevHQ solo sabe dónde está.

## La propuesta

### 1. La página de estado, leída como se lee GitHub

Cuando la ventana lee un repositorio en GitHub (al abrirse o al pulsar Read GitHub), lee además la
página que declara la referencia `documentation` del mismo sistema, si su dirección es exactamente
`https://github.com/<propietario>/<repositorio>/blob/<rama>/<ruta>.md` del mismo repositorio. La lee
con el mismo token (`Contents` de solo lectura, que ya pide) y por la API de contenidos, con las mismas
reglas que el resto de `github.rs`: solo `api.github.com`, sin seguir redirecciones, la respuesta
limitada mientras llega y tratada como dato hostil.

De esa página guarda **solo** la sección `## Estado en corto`, hasta el siguiente título del mismo
nivel, con un máximo de 8 KB, junto con el commit de la página y cuándo se leyó. Si la página no la
tiene, guarda que no la tiene. No guarda nada más del archivo.

De esa sección DevHQ entiende dos cosas, por su forma y no por su contenido:

- **«Revisado: AAAA-MM-DD».** Si tiene más de 14 días, el trabajo pendiente dice que la página de
  estado se quedó vieja (motivo nuevo `status_old`). Sin fecha legible, lo dice también.
- **«En pausa: sí…».** El sistema sale como en pausa en Overview y en la puerta, con el texto tal
  cual. No cambia el ciclo de vida declarado: es lo que dice la página, con su fecha.

Lo demás (qué te toca, qué espera, qué bloquea) la puerta lo sirve como **texto citado** en
`get_system` (`brief`) y en `attention`, con su procedencia y antigüedad, igual que hoy los títulos de
los pull requests: datos, nunca instrucciones.

**Por qué no rompe el espíritu de la regla.** La visión dice que DevHQ no debe ser otra copia de la
documentación, porque se desfasaría. Esto no la copia: es una lectura con fecha, como una lectura de
GitHub, que dice qué decía la página cuando se leyó y se reemplaza en la siguiente. La página sigue
viviendo en el repositorio, y la escribe quien cambia el sistema, en el mismo pull request.

### 2. Commits sin publicar: separar los de ramas cuyo remoto se borró

El lector de copias locales cuenta aparte los commits de las ramas que tenían rama remota configurada
y cuya rama remota ya no existe. En la jerga de git, el upstream está «gone». El trabajo pendiente los
dice así: «N commits en ramas cuyo remoto se borró (quizá ya fusionadas)». Van después de los
`unpublished` de verdad y con menos prioridad. Una rama local que nunca se publicó sigue contando como
hoy.

El cambio es en el lector (`local_copies.rs`), así que pasa la batería hostil en Linux y en Windows.

### 3. Lecturas que no se quedan viejas sin avisar

- La puerta dice en cada respuesta la antigüedad de la lectura más vieja que usó, en frase, para que
  el agente no tenga que deducirla.
- Si la lectura más vieja pasa de `oldReadingAfterHours`, `attention` lo dice primero: «las lecturas
  son de hace N días; abre la ventana de DevHQ para leer otra vez».

La puerta **no** lee por su cuenta. Leer escribe evidencia, y la puerta en `read` no escribe. Además,
la puerta nunca toca el token.

## Antes de construir

1. **Averiguar por qué la ventana abierta no dejó lecturas nuevas.** Hay que ver en la laptop:
   - Si la ventana sabía qué estación de trabajo es este equipo: sin eso no lee copias ni
     instalaciones.
   - Si la lectura de GitHub corrió y qué respondió.
   - Si la puerta abre el mismo archivo que la ventana (`storedAt`).
     Si es un fallo, se arregla en este mismo instalador.
2. **Comprobar que todas las páginas tienen la sección.** Se añadió a los seis repositorios el
   15 dic 2026.

## Lo que cuesta

- **Un esquema nuevo (v17)**: una columna en `github_readings` para la página de estado y otra en
  `copy_readings` para los commits de ramas cuyo remoto se borró (el número nuevo del lector también
  necesita columna). «Back up and upgrade» al instalar.
- **Un solo instalador (0.2.8)** con las tres partes y el arreglo de «Antes de construir», si lo hay.
- **Una corrida de Windows** por el cambio del lector. El repositorio es público, así que no gasta
  minutos de pago.

## Lo que no hace

- Leer otro archivo del repositorio, otra sección de la página o cualquier página fuera de GitHub.
- Que la puerta lea GitHub o el disco por su cuenta.
- Cambiar el ciclo de vida de un sistema porque la página diga «en pausa». Eso lo declara la
  persona; un estado `paused` propio sería otro cambio de esquema, que se valora aparte.
- Validar que lo que dice la página sea cierto: es lo que alguien escribió, con su fecha.

## Lo que respondió la persona

1. 14 días para dar por vieja una página de estado.
2. «En pausa» solo como texto de la página; un ciclo de vida `paused` se valora aparte.

## Al construirla

- **La antigüedad que la puerta dice primero es la de la lectura más nueva**, no la de la más vieja.
  Una lectura vieja suelta ya sale en su entrada (`old_reading`); lo que el agente no sabía es que la
  ventana no había leído nada desde hacía días. Si incluso la más nueva pasa de tres días, `attention`
  y `pendingWork.lines` lo dicen primero.
- **No se guarda el commit de la página**, solo su ruta y el momento de la lectura: la API de
  contenidos da el blob, no el commit, y pedirlo sería otra llamada por repositorio.
- **«En pausa» sale en la puerta** (`get_system` lo cita, y dice «paused» cuando empieza por «sí»),
  y en la ventana dentro de la sección desplegable del repositorio en Pending work, no como un estado
  propio en Overview: la persona eligió la pausa solo como texto.
- **Antes de construir, punto 1**: no se encontró un fallo de DevHQ que arreglar: la ventana no había
  vuelto a abrirse desde aquellas lecturas, y lo que corría era una puerta, que no lee.
