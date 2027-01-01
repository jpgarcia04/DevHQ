# Siguientes pasos

Nota de trabajo, no especificación: dice qué está en marcha y qué toca después para acercar DevHQ a
[docs/vision.md](vision.md), de modo que una sesión nueva (de Claude Code, de Codex o de quien sea)
pueda seguir sin la conversación que la escribió. La [especificación](especificacion.md) sigue
mandando. Cuando un paso se termina, sale de aquí en el mismo commit; cuando no quede ninguno, esta
nota se borra.

Escrita el 6 oct 2026 y puesta al día hasta el 11 oct; reescrita el 30 nov 2026, cuando ya
describía un `main` de esquema v12 que no existía. Lo de octubre (cómo entraron la visión, la
puerta, el registro de cambios, las referencias y la etapa 3, sus checks y la primera carga medida
en las caminatas) queda en la historia de git de esta nota y en
[etapa-3-copias-locales.md](etapa-3-copias-locales.md).

## Estado en corto

- **Revisado:** 2027-01-01
- **En pausa:** no
- **Versión:** 0.2.8 (esquema v17), instalada el 2026-12-17. La 0.2.9, del mismo esquema, falta por instalar.

### Qué cambió

- 2027-01-01: 0.2.9: DevHQ puede leer una vez al día sin abrir la ventana (Settings › Daily reading,
  apagado de fábrica) y dejar una copia verificada del inventario para otra máquina
  (`--export-copy`), como decidió [copia-para-servidor.md](copia-para-servidor.md).
- 2026-12-26: aceptada [copia-para-servidor.md](copia-para-servidor.md): una copia del inventario para
  consultarlo desde otra máquina, y lecturas sueltas con la ventana cerrada. Sin código.
- 2026-12-16: [#43](https://github.com/jpgarcia04/DevHQ/pull/43), 0.2.8: DevHQ lee la sección «Estado en corto» de la página de estado con
  cada repositorio en GitHub (motivo `status_old` a los 14 días), cuenta aparte los commits de ramas
  cuyo remoto se borró (`gone_branches`) y la puerta dice primero cuando sus lecturas son viejas.
- 2026-12-07: [#40](https://github.com/jpgarcia04/DevHQ/pull/40), 0.2.7: la puerta responde en
  frases «¿cómo va este sistema?» y «¿en qué trabajé últimamente?».
- 2026-12-02: [#39](https://github.com/jpgarcia04/DevHQ/pull/39), 0.2.6: qué tenía la rama principal
  en GitHub que una copia o lo instalado no tiene.

### Te toca a JP

- Instalar la 0.2.9 encima y, si quieres datos frescos sin abrir DevHQ, activar Settings › Daily reading.
- Lo de «Lo que solo se puede hacer en la laptop», abajo: Claude Code y Codex registrados de verdad
  con la ventana abierta.

### Espera a un agente

- Probar en la laptop la tarea diaria, y abrir en Linux una copia hecha en Windows.
- Mandar la copia al servidor, cuando haya servidor.

### Bloqueado por

- Nada.

### Decisiones abiertas

- La próxima prioridad después de la 0.2.8 y la propuesta de abrir una referencia («Qué hacer, en
  orden», abajo).

### Siguiente paso

Instalar la 0.2.9 y comprobar que la lectura diaria corre y lo dice en Settings.

_Formato común del ecosistema de JP: las mismas secciones, con los mismos títulos, en la página de
estado de cada repositorio, para que una persona, un agente o DevHQ sepa en un minuto en qué va.
Quien cambie algo de esto (un PR fusionado, una medida, una reinstalación, una decisión) lo pone al
día en el mismo PR, con la fecha de «Revisado». Lo que no se sabe se escribe como pregunta, nunca se
inventa._

## Dónde está `main`

Versión 0.2.8, esquema v17. Desde octubre entraron, además de lo de entonces, la actualización
explícita de un inventario antiguo con su respaldo verificado, los datos de desarrollo separados
de los de uso, los datos fuera de AppData
([#22](https://github.com/jpgarcia04/DevHQ/pull/22)), las instalaciones (v14,
[#23](https://github.com/jpgarcia04/DevHQ/pull/23)), los lectores confinados a los discos de este
equipo ([#24](https://github.com/jpgarcia04/DevHQ/pull/24)), el techo de acceso que pone el registro
de un cliente en la puerta ([#27](https://github.com/jpgarcia04/DevHQ/pull/27)), el trabajo pendiente
en Overview y en `attention` ([#32](https://github.com/jpgarcia04/DevHQ/pull/32),
[#33](https://github.com/jpgarcia04/DevHQ/pull/33)), el token de GitHub de solo lectura en el almacén
del sistema y la lectura de los repositorios en GitHub (v15,
[#35](https://github.com/jpgarcia04/DevHQ/pull/35),
[#36](https://github.com/jpgarcia04/DevHQ/pull/36)). En la 0.2.5, la puerta da el trabajo pendiente
también en palabras (`says`, `read` y `lines`), las mismas de Overview, porque un modelo local que
leía solo los códigos y las horas confundía los motivos e inventaba antigüedades. En la 0.2.6 (v16),
la lectura de GitHub trae también los commits más nuevos de la rama principal, y el trabajo pendiente
dice qué tenía la rama que una copia o lo instalado no tenía (`main_ahead`,
[leer-github.md](leer-github.md)); pide añadir `Contents` de solo lectura al token. En la 0.2.7, la puerta responde en frases también
«¿cómo va este sistema?» (`brief` en `get_system`, que ya no pide el tipo) y «¿en qué trabajé
últimamente?» (`activity` en `list_systems`), y cada ranking de `attention` (`needsAttention`); con
`brief: true`, solo las frases. En la 0.2.8 (v17), la lectura de GitHub trae la sección «Estado en
corto» de la página de estado de cada sistema, los commits de ramas cuyo remoto se borró van aparte
y la puerta dice primero cuando sus lecturas son viejas ([estado-en-corto.md](estado-en-corto.md)).
Lo que hace cada
cosa está en la especificación; el orden, en su «Evolución prevista».

## Qué hacer, en orden

1. **Decidir la próxima prioridad**, contrastando DevHQ tal como está con
   [docs/vision.md](vision.md) y sus preguntas. La especificación apunta como siguiente el historial
   de las lecturas de GitHub en la ventana, automatizaciones con resultado e historial, y evidencias
   contextualizadas («Evolución prevista», paso 9), pero ninguna está elegida. Antes, ver con el uso si
   `main_ahead` sirve o estorba: por fechas, una aplicación cuyo ejecutable cambia poco tendrá casi
   siempre commits más nuevos que su archivo.
2. **Una propuesta, no decidida: abrir una referencia, si la persona lo quiere**, solo como
   subproducto: un comando Rust `open_reference(id)` que lee la referencia de SQLite y abre en el
   navegador solo URL http(s); la ventana nunca pasa una URL y el WebView no gana plugin ni permiso.
   Una ruta no se abre hasta que DevHQ sepa en qué estación corre, y entonces solo se muestra la
   carpeta en el explorador, nunca se abre un archivo: abrir una ruta que escribió un agente podría
   ejecutar un programa.

No conviene hacer todavía: una tabla genérica de entidades, un motor de grafos, una entidad
«proyecto», event sourcing, permisos por agente ni descubrir repositorios por su cuenta.

## Lo que solo se puede hacer en la laptop

- Lo pendiente de la puerta en [docs/puerta-para-agentes.md](puerta-para-agentes.md): Claude Code y
  Codex registrados de verdad leyendo y escribiendo con la ventana abierta, y una puerta lanzada
  desde la app de escritorio de Claude (MSIX) con el ejecutable instalado.
- `npm run e2e:native` en Windows a mano, que se niega a correr mientras existan los datos de
  desarrollo (ver «Native walk» en `CLAUDE.md`). El workflow de Windows lo corre en cada pull request
  que lo necesita.

Una sesión en la nube corre todo lo demás, incluido `npm run e2e:native` sobre WebKitGTK en Linux
(ver «Cloud sessions» en `CLAUDE.md`).
