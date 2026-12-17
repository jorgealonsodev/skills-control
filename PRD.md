# PRD: Skills Control

| | |
|---|---|
| Versión | 0.2 (borrador) |
| Fecha | 17-12-2026 |
| Plataforma | Linux |
| Tecnología | Rust + Tauri 2 |
| Comando | `skills-control` |

## 1. Resumen

Skills Control es una ventana pequeña que muestra las skills instaladas, agrupadas por origen, y permite activarlas o desactivarlas con un tick. El usuario elige arriba en qué harnesses (Claude Code, OpenCode, Codex…) se aplica cada cambio.

## 2. Problema

En el equipo de referencia hay 207 skills distintas repartidas en 12 harnesses, y 79 de ellas están en más de un sitio (recuento del 17-12-2026). Hoy:

- No hay una vista única de qué skills hay ni de dónde salen.
- Cada harness las desactiva a su manera, o no ofrece ninguna.
- El script `skills-group` solo cubría Claude Code y Gentle Shell, y solo por grupos enteros. Se eliminó el 17-12-2026: esta aplicación lo sustituye.
- `gentle-ai sync` vuelve a instalar las skills que se habían quitado.

## 3. Objetivos

1. Ver todas las skills por grupos en una sola ventana.
2. Desactivar o activar una skill, varias o un grupo entero.
3. Elegir en qué harnesses se aplica.
4. No perder nunca una skill: todo cambio se puede revertir.
5. Guardar una copia del estado en un momento dado y poder volver a ella.

### Fuera de alcance en la v1

- Instalar, actualizar, editar o borrar skills.
- Copiar una skill a un harness que no la tiene, salvo al restaurar una copia en la que sí estaba.
- Copias programadas o en la nube.
- Skills de proyecto (`.claude/skills` dentro de un repositorio). Solo las del usuario.
- Grupos creados a mano.
- Windows y macOS.
- Equipos remotos.

## 4. Decisiones tomadas

| Tema | Decisión |
|---|---|
| Interfaz | Ventana con Tauri 2 |
| Ticks | Harnesses arriba y un solo tick por skill |
| Aplicación | Al momento, con botón Deshacer |
| Grupos | Por origen, calculados automáticamente |
| Skills que vuelven tras un sync | Avisar y ofrecer desactivarlas otra vez |
| Harnesses | Todos los detectados en el equipo |
| Copias de seguridad | Manuales, con nombre y fecha, y restaurables |
| Licencia | MIT, con repositorio público |
| Script `skills-group` | Sustituido y eliminado; no había respaldos que importar |

## 5. Interfaz

Una sola pantalla:

```
┌ Skills Control ───────────────────────────────────────────┐
│ Harnesses  [✓ Claude] [✓ OpenCode] [  Codex] [  Pi] …     │
│ Buscar: [______________]           [Copias] [Deshacer]    │
├───────────────────────────────────────────────────────────┤
│ ⚠ Han vuelto 3 skills que tenías desactivadas.            │
│                              [Ver] [Desactivar otra vez]  │
├───────────────────────────────────────────────────────────┤
│ ▾ [–] gentle-ai                             12 de 14      │
│     [✓] branch-pr       Create Gentle AI pull requests…   │
│     [ ] go-testing      Apply focused Go testing patterns │
│     [–] judgment-day    Solo en Claude                    │
│ ▸ [✓] figma (plugin)                        17 de 17      │
│ ▸ [✓] Tuyas                                 61 de 61      │
└───────────────────────────────────────────────────────────┘
```

### Estados del tick

| Tick | Significado | Al pulsarlo |
|---|---|---|
| `[✓]` | Activa en todos los harnesses marcados que la tienen | La desactiva en todos ellos |
| `[ ]` | Desactivada en todos ellos | La activa en todos ellos |
| `[–]` | Activa en unos y desactivada en otros | La activa en todos ellos |
| Candado | Ese harness no permite desactivarla | Nada; al pasar el ratón explica el motivo |

El tick del grupo sigue las mismas reglas con todas las skills que contiene.

### Ventana de copias

```
┌ Copias de seguridad ──────────────────────────────────────┐
│ [Crear copia]                                             │
│ Antes de limpiar SEO   17-12-2026 18:30   207 skills      │
│                    [Ver cambios] [Restaurar] [Eliminar]   │
│ Automática             17-12-2026 18:42   207 skills      │
│                    [Ver cambios] [Restaurar] [Eliminar]   │
└───────────────────────────────────────────────────────────┘
```

### Selección múltiple

Con Mayús o Ctrl se seleccionan varias filas. Pulsar el tick de una de ellas aplica el cambio a toda la selección.

## 6. Requisitos funcionales

**Harnesses**

- **RF-01.** Al abrirse, detecta los harnesses comprobando si existe su carpeta de skills y si su programa está instalado.
- **RF-02.** Si solo existe la carpeta, lo muestra como "programa no encontrado" y sin marcar.
- **RF-03.** Recuerda qué harnesses estaban marcados la última vez. En el primer arranque no marca ninguno y pide elegir.

**Lista**

- **RF-04.** Muestra las skills presentes en al menos un harness marcado, cada una una sola vez.
- **RF-05.** Cada fila lleva el nombre, la primera frase de su descripción y, si el estado es mixto, en qué harnesses está activa.
- **RF-06.** Las skills desactivadas siguen en la lista.
- **RF-07.** El buscador filtra por nombre y descripción.
- **RF-08.** Con el filtro puesto, el tick de grupo actúa solo sobre las skills visibles y lo indica.

**Activar y desactivar**

- **RF-09.** El cambio se aplica al momento en los harnesses marcados que tienen la skill. Nunca la instala en los demás.
- **RF-10.** Si falla en algún harness, mantiene los cambios que sí funcionaron, muestra el estado real y dice dónde falló y por qué.
- **RF-11.** Deshacer revierte la última acción completa, aunque afecte a un grupo y a varios harnesses.
- **RF-12.** Avisa de que el cambio se verá en la próxima sesión del harness.
- **RF-13.** Si desactivar una skill en un harness la quita también de otro que lee la misma carpeta, avisa antes de aplicarlo.

**Skills que vuelven**

- **RF-14.** Guarda qué skills desactivó el usuario y en qué harness.
- **RF-15.** Al abrirse, compara ese registro con el estado real. Si alguna vuelve a estar activa, muestra el aviso.
- **RF-16.** "Desactivar otra vez" las desactiva juntas. Si se descarta el aviso, pasan a considerarse activas.

**Copias de seguridad**

- **RF-17.** "Crear copia" guarda el estado de ese momento en todos los harnesses detectados, estén marcados o no. Permite ponerle un nombre; si se deja vacío, usa la fecha y la hora.
- **RF-18.** Cada copia contiene los ficheros de todas las skills, activas y desactivadas, en qué harness estaba cada una y si estaba activa. También guarda qué plugins de Claude Code estaban activos, pero no sus ficheros.
- **RF-19.** "Ver cambios" compara la copia con el estado actual: qué se activaría, qué se desactivaría, qué skills faltan y cuáles han cambiado de contenido.
- **RF-20.** Al restaurar se elige entre dos opciones:
  - **Solo los ticks** (por defecto): deja activas y desactivadas las mismas que entonces, sin tocar el contenido de ninguna.
  - **Ticks y contenido**: además recupera las skills que falten y devuelve las modificadas a la versión de la copia.
- **RF-21.** Restaurar muestra antes los cambios y pide confirmación. Se puede limitar a los harnesses que se elijan.
- **RF-22.** Antes de restaurar, crea una copia automática del estado actual. Se conservan las 5 automáticas más recientes; las manuales no se eliminan solas.
- **RF-23.** Las skills instaladas después de la copia no se tocan. Se enumeran en el resumen.
- **RF-24.** Eliminar una copia pide confirmación y no afecta a las skills instaladas.

## 7. Grupos por origen

Cada skill pertenece a un solo grupo. Se asigna el primero que coincida:

| Orden | Grupo | Cómo se reconoce |
|---|---|---|
| 1 | De serie | Viene dentro del propio harness (por ejemplo `gentle-pi` o `~/.codex/skills/.system`) |
| 2 | Plugin: nombre | Está en un plugin instalado de Claude Code |
| 3 | gentle-ai | Su nombre está entre las skills que trae gentle-ai |
| 4 | Repositorio | Figura en `~/.agents/.skill-lock.json`, por ejemplo `usestrix/strix` |
| 5 | Tuyas | Todas las demás |

Si la misma skill tiene orígenes distintos según el harness, se usa el de orden más alto y el detalle muestra los demás.

La coincidencia por nombre puede equivocarse si una skill propia se llama igual que una de gentle-ai. En ese caso se compara también el contenido de `SKILL.md`, y si difiere se indica en la fila.

## 8. Cómo se desactiva en cada harness

Regla general: usar el mecanismo propio del harness si se ha comprobado que funciona. Si no existe, mover la carpeta a un respaldo.

| Harness | Carpeta | Mecanismo propuesto | Estado |
|---|---|---|---|
| Gentle Shell | `~/.gentle-shell/agent/skills` | Entrada `-ruta` en `skills` de `settings.json` | **Comprobado** el 17-12-2026 |
| Gentle Shell, de serie | Paquete `gentle-pi` | Ninguno: se muestran con candado | **Comprobado** que no se puede |
| Pi | `~/.pi/agent/skills` | Igual que Gentle Shell | **Comprobado** el 17-12-2026 |
| Claude Code | `~/.claude/skills` | Mover la carpeta | `skillOverrides` existe, pero no se puede comprobar sin sesión: se mueve la carpeta |
| Claude Code, plugins | Caché de plugins | `claude plugin disable --scope user`, solo el plugin entero | **Comprobado** el 17-12-2026 |
| OpenCode | `~/.config/opencode/skills` | Entrada `skill` en `deny` en `permissions` (v2) | **Comprobado** en la configuración; falta verlo en una sesión |
| Codex | `~/.codex/skills` | `[[skills.config]]` con `enabled = false`; `path` apunta al `SKILL.md` | **Comprobado** el 17-12-2026 |
| Gemini | `~/.gemini/skills` | `skills.disabled` en `~/.gemini/settings.json` | **Comprobado** el 17-12-2026 |
| Qwen, Copilot, Kiro, Trae | Carpeta propia de cada uno | Mover la carpeta | Sin mecanismo propio comprobado: se mueve la carpeta |
| Windsurf, Antigravity | Carpeta propia de cada uno | Mover la carpeta | Sin mecanismo propio comprobado: se mueve la carpeta |

### Carpetas compartidas

OpenCode también lee `~/.claude/skills` y `~/.agents/skills`, y Gentle Shell también lee `~/.agents/skills`. Esto tiene dos consecuencias:

- Desactivar una skill solo en la carpeta de OpenCode no basta si sigue en la de Claude.
- Mover una skill de la carpeta de Claude la quita también de OpenCode.

Por eso la aplicación tiene que calcular el estado a partir de **todas** las carpetas que lee cada harness, no solo de la suya. `~/.agents/skills` no aparece como harness.

### Skills de plugins

Los plugins de Claude Code se activan o desactivan enteros. Sus skills se listan con candado individual, y el tick útil es el del grupo.

## 9. Seguridad de los datos

- **RS-01.** Nunca borra una skill. Las que mueve van a `~/.local/share/skills-control/disabled/<harness>/<skill>`.
- **RS-02.** Los enlaces simbólicos se mueven como enlaces, sin tocar su destino, y se restauran en la misma ruta.
- **RS-03.** Si al activar una skill ya existe otra con el mismo nombre, no la sobrescribe: pregunta cuál conservar.
- **RS-04.** Al editar una configuración cambia solo sus propias entradas y conserva el resto, incluidos comentarios y permisos del fichero.
- **RS-05.** Escribe las configuraciones de forma atómica y con copia previa. Si el fichero cambió desde que lo leyó, vuelve a leerlo antes de escribir.
- **RS-06.** Esos ficheros pueden contener tokens. No muestra ni registra su contenido, y las copias conservan los permisos originales.
- **RS-07.** Las copias se guardan en `~/.local/share/skills-control/snapshots/`, accesibles solo para el usuario. No incluyen los ficheros de configuración completos, solo las entradas de skills, para no duplicar tokens.
- **RS-08.** Una copia solo aparece en la lista cuando se ha terminado de escribir y se ha verificado. Antes de restaurar se vuelve a verificar, y si está dañada no se aplica nada.
- **RS-09.** Los enlaces se guardan como enlaces, junto con una copia de su contenido por si el destino desaparece.
- **RS-10.** Funciona sin root y sin conexión. No envía datos.

## 10. Diseño técnico

```
skills-control/
├── crates/core/      Lógica sin interfaz: detección, grupos, estado y cambios
│   └── adapters/     Un módulo por harness
├── src-tauri/        Ventana y comandos que llaman a core
└── ui/               HTML, CSS y TypeScript, sin framework
```

Cada harness implementa la misma interfaz:

```rust
trait Harness {
    fn detect(&self) -> Detection;
    fn read_dirs(&self) -> Vec<PathBuf>;          // todas las carpetas que lee
    fn list(&self) -> Result<Vec<SkillState>>;
    fn can_toggle(&self, skill: &SkillId) -> Toggle; // permitido, o motivo
    fn set_enabled(&self, skill: &SkillId, on: bool) -> Result<Change>;
    fn revert(&self, change: &Change) -> Result<()>;
}
```

- **Registro:** `~/.local/state/skills-control/state.json`, con las skills desactivadas, los harnesses marcados y la última acción.
- **Copias:** un fichero `.tar.zst` por copia, con un manifiesto que incluye la versión del formato y la suma SHA-256 de cada fichero. El contenido repetido entre harnesses se guarda una sola vez.
- **Configuraciones:** `toml_edit` para TOML, y un editor de JSON que conserve orden y comentarios.
- **Dependencia del sistema:** WebKitGTK 4.1, ya presente en el equipo de referencia (2.52.6).

## 11. Requisitos no funcionales

- Lista visible en menos de 1 segundo con 300 skills.
- Cambio de una skill en menos de 200 ms cuando basta con editar un fichero. Si hay que llamar al programa del harness, se muestra que está trabajando.
- Manejable entera con el teclado: flechas, espacio para el tick y Ctrl+F para buscar.
- Sigue el tema claro u oscuro del sistema.
- Interfaz en español en la v1, con los textos en un fichero aparte.
- Se distribuye como `.deb` y AppImage, con icono en el menú.

## 12. Fases

**Fase 0. Comprobar los mecanismos.** Para cada harness: desactivar una skill de prueba, ver si deja de cargarse, reactivarla y anotar qué carpetas lee. El resultado sustituye la columna "Estado" del apartado 8. Sin esto no se empieza la interfaz.

**Fase 1. Núcleo.** Detección, grupos, registro y los adaptadores de Claude Code y Gentle Shell, con pruebas sobre una carpeta personal falsa.

**Fase 2. Ventana.** Pantalla completa del apartado 5 con esos dos harnesses.

**Fase 3. Resto de harnesses.** Un adaptador cada vez, según lo comprobado en la fase 0.

**Fase 4. Copias de seguridad.** Crear, comparar, restaurar y eliminar.

**Fase 5. Aviso de skills que vuelven y paquetes** `.deb` y AppImage.

## 13. Criterios de aceptación

1. Con Claude y Gentle Shell marcados, desactivar una skill que está en los dos la quita de ambos en la siguiente sesión. Activarla la devuelve.
2. Desactivar un grupo y pulsar Deshacer deja carpetas, enlaces y configuraciones como estaban.
3. Una skill activa solo en uno de los harnesses marcados aparece con el tick a medias y dice en cuál.
4. Después de que `gentle-ai sync` reinstale una skill desactivada, al abrir la aplicación aparece el aviso y un botón la desactiva otra vez.
5. Las 16 skills de serie de Gentle Shell aparecen con candado y su explicación.
6. Si una configuración no se puede escribir, la aplicación lo dice y el tick refleja el estado real.
7. Desactivar en Claude una skill que OpenCode lee de la misma carpeta muestra antes el aviso.
8. Editar una configuración no altera ninguna entrada ajena.

9. Crear una copia, desactivar un grupo y restaurar solo los ticks deja activas las mismas skills que al crearla.
10. Crear una copia, borrar a mano una skill y restaurar ticks y contenido la recupera idéntica.
11. Una skill instalada después de la copia sigue en su sitio tras restaurar.
12. Si una copia está dañada, la aplicación lo dice y no cambia nada.

## 14. Riesgos

| Riesgo | Qué se hace |
|---|---|
| Un harness cambia su formato en una actualización | Adaptadores aislados; si no reconoce el formato, pasa a solo lectura |
| El harness tiene la skill marcada como desactivada y la sigue cargando | La fase 0 lo prueba con sesiones reales; si pasa, se mueve la carpeta |
| El harness está abierto y reescribe su configuración | Releer antes de escribir y comprobar después |

## 15. Preguntas abiertas

1. ¿Hace falta también la interfaz en inglés?

## 16. Fuentes

- Comprobaciones en el equipo de referencia, 17-12-2026: recuento de skills, versiones y pruebas de exclusión en Gentle Shell.
- OpenCode: <https://opencode.ai/docs/skills>, <https://opencode.ai/v2/docs/permissions/>
- Codex: <https://developers.openai.com/codex/skills>, <https://developers.openai.com/codex/config-reference>, <https://github.com/openai/codex/issues/21425>
- Gemini CLI: <https://geminicli.com/docs/cli/skills/>
- Claude Code, `skillOverrides`: <https://github.com/anthropics/claude-code/issues/56494>, <https://claudeissues.com/issue/66496-skilloverrides-off-does-not-block-explicit-slash-command-invocation>
- Pi: `docs/settings.md` y `docs/packages.md` del paquete instalado (1.10.0)
