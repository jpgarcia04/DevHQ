# Una copia para consultar DevHQ desde otra máquina

Estado: **propuesta** (25 dic 2026), sin código. La persona ya eligió lo de fondo: tener en casa un
servidor siempre prendido que conteste preguntas sobre sus sistemas, con una copia que le manda su
estación de trabajo. Cómo lo hace DevHQ queda aceptado si fusiona el pull request que trae este
documento. Hasta que se construya mandan la [especificación](especificacion.md) y las reglas de
`CLAUDE.md` tal como están; el cambio que lo construya reescribe las dos en el mismo commit.

## El problema

La persona quiere preguntar «¿cómo va este sistema?» o «¿qué tengo más descuidado?» desde otro aparato,
también con su estación de trabajo apagada. Hoy no se puede por dos razones:

1. **El inventario vive en una sola máquina.** Copiar el archivo a mano con DevHQ abierto pierde sin
   avisar lo que siga en el log. **Back up now** hace una copia buena, pero hay que pulsarlo.
2. **Las lecturas solo se refrescan al abrir la ventana.** Si la persona no la abre en una semana, la copia
   sería puntual y contaría cosas de hace una semana.

Lo que no falta: la puerta ya sirve cualquier inventario del esquema actual con
`devhq --mcp --database <copia> --access read`, ya contesta en frases y ya dice primero cuándo sus
lecturas son viejas.

## La propuesta

### 1. `devhq --export-copy <carpeta>`

Un modo sin ventana que hace una copia verificada y termina. Es la de Back up now (`VACUUM INTO` desde una
conexión de solo lectura, comprobación de integridad y versión, `.partial` y nombre final), con tres
diferencias:

- Va a la carpeta que se le da, no a `backups/`, y con un nombre fijo que **sustituye al anterior**: es algo
  para mandar, no historial. Nunca escribe dentro de la carpeta de datos.
- Solo acepta el esquema actual. No crea, actualiza ni recupera un inventario: si hace falta algo de eso,
  falla y lo dice.
- **No abre red ni sabe a dónde va la copia.** La manda otro programa.

### 2. `devhq --read-once`

Un modo sin ventana que hace una vez lo mismo que la ventana al abrirse (copias locales, instalaciones y
repositorios en GitHub de esta estación) y termina. Mismos lectores, mismos procesos confinados, mismos
plazos, mismas reglas sobre rutas. Una lectura hecha así queda en la historia como cualquier otra, con su
hora.

- Lo lanza una tarea programada que la persona crea o quita desde Settings, apagada de fábrica.
- Si hay una ventana abierta, no lee.
- No es un servicio: no queda nada corriendo entre una lectura y la siguiente.
- No comprueba direcciones HTTP ni supervisa. Eso sigue siendo de la ventana.

Cambia dos frases que hoy son regla: «no funciona en segundo plano» y «nunca con la ventana cerrada». La
visión ya preveía que haría falta decidirlo de forma explícita («Supervisión con la ventana cerrada»); esto
es menos: lecturas sueltas, sin avisos.

### 3. En el servidor

- Corre la puerta sobre la copia, en `read`. DevHQ no tiene ahí ventana, ni token de GitHub, ni
  `this-workstation.json`, así que no puede leer nada por su cuenta.
- El ejecutable tiene que entender el mismo esquema que la copia. Si no, la puerta la rechaza, como hoy: al
  actualizar una máquina se actualiza la otra.

## Lo que no cambia

- **El token de GitHub no sale del almacén del sistema** de la estación de trabajo.
- **DevHQ observa y no opera.** El servidor no puede pedir nada a la estación, ni una lectura.
- **La puerta no lee por su cuenta**, ni en la estación ni en el servidor.
- **DevHQ no cambia cómo habla.** Que la respuesta en voz alta sea corta y sin jerga le toca a quien la
  dice, a partir de las frases que ya da la puerta.

## Lo que hay que saber

- **La copia lleva el inventario entero**: nombres de sistemas y equipos, rutas, repositorios, títulos de
  pull requests y las notas de incidencias y eventos. No hay contraseñas, porque DevHQ no las guarda, pero
  si alguien escribió una en una nota, viaja. El disco del servidor tiene que estar cifrado.
- **La edad de la copia y la de las lecturas son distintas.** La puerta dice la segunda; la primera la dice
  quien la manda.
- **No está probado entre dos máquinas.** Antes de construir: una copia hecha en Windows, abierta por la
  puerta en Linux, con datos inventados.

## Lo que cuesta

- Ningún cambio de esquema previsto.
- Un instalador nuevo, que se junta con lo siguiente que lo pida.
- Una corrida de Windows: toca los lectores, la carpeta de datos y el candado de la ventana.

## Qué se descartó

- **Que la puerta en `read` pueda copiar.** `backup` escribe en el disco y por eso exige más acceso; bajarlo
  daría a cualquier cliente de lectura una forma de escribir archivos.
- **Que el servidor sea la casa del inventario** y la ventana se conecte a él. Pide red, cuentas y
  sincronización, y las lecturas locales solo se pueden hacer en la estación.
- **Un servicio siempre prendido** en la estación. Para refrescar una copia basta con arrancar y terminar.
