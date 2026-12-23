# Fase 37, parte 2 — Publicar, Git y corrector, con cuatro agentes en paralelo

**Objetivo:** conexiones SFTP y FTPS (F06), sincronizar con el servidor (F07), Git (F17) y corrector ortográfico (F28).

**Antes de empezar:** la [parte 1](2026-12-23-fase37-parte1-trabajo-local.md) está integrada y revisada, y el usuario ha dado el
visto bueno. Publicar y Git usan su ventana Comparar (`show_diff`). Las decisiones, las bibliotecas aprobadas y las **reglas
comunes** son las de la parte 1.

## Paso 0. Base común (coordinador)

- Las ventanas Publicar, Conexiones y Git, con sus menús y textos, y las bibliotecas `russh`, `russh-sftp`, `tokio`, `suppaftp`,
  `keyring` y `spellbook`.
- `transport.rs`, que comparten las tareas 1 y 2: `trait Remote` (`list`, `read`, `write`, `mkdir`, `remove_file`), `Entry`,
  `RemoteError`, `Connection`, `connect` y `connections_of`. Sus firmas no cambian durante la ejecución.

## Tareas

### 1. Conexiones SFTP y FTPS (F06) — `transport.rs`, `tool-connections.html`, puertos 9620–9624

- SFTP con contraseña o clave (Ed25519 y RSA-SHA2, con frase de paso). FTPS explícito con el certificado siempre verificado. Nunca
  FTP sin cifrar.
- Primera conexión: enseñar la huella `SHA256:` y pedir que se acepte. Si cambia, no conectar y decirlo claro.
- Subida atómica cuando el servidor lo permita. Plazos de conexión y de lectura.
- Rutas confinadas a la carpeta remota del sitio; se rechazan los nombres del servidor con `..`, `/` o `\`.
- Contraseñas en el almacén del sistema, tras una interfaz sustituible en las pruebas; sin almacén, se piden cada vez.
  `config.json` guarda las conexiones sin secretos.
- Ventana Conexiones: crear, editar, borrar y probar.
- **Aceptación:** pruebas contra un servidor SSH y un FTPS mínimos en el propio proceso, con huella cambiada, contraseña mala, corte a
  mitad y certificado no válido.

### 2. Publicar y sincronizar (F07) — `publish.rs`, `tool-remote.html`, puertos 9625–9629

- Comparar el sitio con el servidor en un hilo, con avance y cancelar. Lista por archivo: subir, bajar, igual, conflicto, solo aquí o
  solo allí, con casilla. «Ver diferencias» llama a `show_diff`.
- Decidir por contenido: guardar por conexión la huella de lo último sincronizado, con el tamaño y la fecha remotos; sin ese dato y con
  el mismo tamaño, leer el remoto.
- Un conflicto nunca se marca solo. Borrar, aquí o allí, va siempre desmarcado y pide confirmación con el número de archivos.
- Lo bajado conserva antes el original, se escribe entero o nada y nunca fuera del sitio. Antes de escribir se vuelve a mirar que el
  destino no cambió. Lo que tenga cambios sin guardar se avisa.
- Exclusiones por sitio: de serie `.git` y `node_modules`; plantillas y biblioteca, opcionales.
- Se desarrolla contra un `Remote` de memoria; el coordinador lo une con la tarea 1.
- **Aceptación:** nada se borra ni se pisa sin haberlo enseñado, y un corte a mitad deja dicho qué se hizo.

### 3. Git (F17) — `git.rs`, `tool-git.html`, puertos 9630–9634

- El `git` instalado, sin intérprete de órdenes, con `--` ante las rutas, salida `-z` y `GIT_TERMINAL_PROMPT=0`; las credenciales, las
  que Git ya tenga. En consultas, sin `core.fsmonitor`, diff externo ni textconv, para que abrir un repositorio ajeno no ejecute nada.
- Estado, preparar y quitar, diferencias, commit, ramas (ver, crear, cambiar), historial, traer, integrar solo con avance rápido y enviar.
- Nunca forzar un envío ni descartar en bloque. Descartar los cambios de un archivo pide confirmación y conserva copia.
- Con pestañas sin guardar, se avisa antes de cambiar de rama o integrar; después se revisa el disco.
- Se explica cuando no hay Git, repositorio, identidad o rama remota, y cuando hay conflictos. Una orden larga se puede cancelar.
- **Aceptación:** pruebas con repositorios temporales y un remoto local; nunca con el de Temiktli ni con la configuración del usuario.

### 4. Corrector ortográfico (F28) — `spell.rs`, puertos 9645–9649

- `spellbook` con diccionarios Hunspell de `data_dir()/dictionaries/` y, en Linux, los del sistema. No descarga ni incrusta ninguno: el
  informe dirá qué licencias tienen los habituales de los siete idiomas, para que decida el usuario.
- En el código, subrayar solo el texto de la página y los atributos `alt` y `title`. En el lienzo, sin ensuciar el documento guardado.
- Idioma por `lang` de la página o elegido. Sugerencias, «Añadir al diccionario» y «Omitir». Preferencia para encenderlo; sin
  diccionarios, explica dónde ponerlos y abre la carpeta.
- **Aceptación:** teclear en una página de 1 MB no se resiente, y guardar no añade nada al archivo.

## Integración y cierre (coordinador)

1. Leer cada diff e integrar en este orden: conexiones, publicar, Git, corrector. Unir conexiones y publicar con una prueba completa
   contra el servidor SFTP de prueba.
2. Batería completa y tamaño del instalador.
3. Dos revisiones independientes: seguridad (conexiones, publicar y Git) y pérdida de datos (publicar, Git y corrector). Una pasada de
   correcciones, cada una con su prueba.
4. Documentación, informe al usuario y preguntar antes de subir. Antes de publicar una versión conviene probar SFTP y FTPS con un
   servidor real que elija el usuario.
