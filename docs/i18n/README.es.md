<p align="center"><a href="../../README.md">简体中文</a> | <a href="README.zh-Hant.md">繁體中文</a> | <a href="README.en.md">English</a> | <a href="README.ja.md">日本語</a> | <b>Español</b> | <a href="README.vi.md">Tiếng Việt</a> | <a href="README.de.md">Deutsch</a></p>

<p align="center">
  <img src="../../assets/icon/qingjian-mark.svg" alt="Icono de Qingjian" height="108">
</p>

<h1 align="center">青简 Qingjian</h1>

<p align="center"><strong>Inteligencia local. Frases precisas.</strong></p>

<p align="center">
  <a href="https://qingjian.app/download"><img src="https://img.shields.io/github/v/release/qingjian-team/qingjian?label=stable" alt="stable release"></a>
  <a href="https://github.com/qingjian-team/qingjian/releases"><img src="https://img.shields.io/github/downloads/qingjian-team/qingjian/total?label=downloads" alt="GitHub downloads"></a>
  <a href="https://github.com/qingjian-team/qingjian/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://img.shields.io/github/actions/workflow/status/qingjian-team/qingjian/ci.yml?branch=main&amp;label=CI" alt="CI"></a>
  <a href="https://github.com/qingjian-team/qingjian/stargazers"><img src="https://img.shields.io/github/stars/qingjian-team/qingjian?style=flat&amp;label=Stars" alt="GitHub Stars"></a>
  <a href="../../LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
  <a href="https://qingjian.app/docs/getting-started/install"><img src="https://img.shields.io/badge/macOS-13%2B-blue?logo=apple&amp;logoColor=white" alt="macOS 13+"></a>
  <a href="https://qingjian.app/docs/getting-started/install"><img src="https://img.shields.io/badge/Windows-10%2F11-blue?logo=data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0id2hpdGUiIGQ9Ik0wIDBoMTEuNHYxMS40SDB6TTEyLjYgMEgyNHYxMS40SDEyLjZ6TTAgMTIuNmgxMS40VjI0SDB6TTEyLjYgMTIuNkgyNFYyNEgxMi42eiIvPjwvc3ZnPg==" alt="Windows 10/11"></a>
  <a href="https://qingjian.app/docs/platforms/linux"><img src="https://img.shields.io/badge/Linux-Fcitx5%20%7C%20IBus%20%7C%20Fcitx4-blue?logo=linux&amp;logoColor=white" alt="Linux: Fcitx5, IBus, Fcitx4"></a>
  <a href="https://qingjian.app/docs/platforms/android"><img src="https://img.shields.io/badge/Android-8.0%2B%20preview-lightgrey?logo=android&amp;logoColor=white" alt="Android 8.0+: versión preliminar"></a>
</p>

<p align="center">
  <a href="https://trendshift.io/repositories/233641?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-233641"><img src="https://trendshift.io/api/badge/trendshift/repositories/233641/daily?language=Rust" alt="qingjian-team/qingjian | Trendshift" width="250" height="55"></a>
  <a href="https://trendshift.io/repositories/233641?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-233641"><img src="https://trendshift.io/api/badge/trendshift/repositories/233641/daily" alt="qingjian-team/qingjian | Trendshift" width="250" height="55"></a>
</p>

Qingjian es un método de entrada pinyin inteligente, de código abierto y multiplataforma. Frases, correcciones y aprendizaje ocurren en tu dispositivo: sin cuenta y sin subir lo que escribes.

https://github.com/user-attachments/assets/d145fde9-a641-4543-8b15-dd7a2685de3d

El vídeo muestra Qingjian escribiendo frases largas con un modelo de frases local en macOS.

## Lo más destacado

- **Modelos de frases en el dispositivo**: dos modelos que funcionan totalmente sin conexión y se descargan en «Experimental» de los ajustes. Zhiyi, entrenado y cedido bajo licencia por el autor de [Zhiyi IME](https://github.com/dd1000001000/zhiyi_ime), lee el texto anterior al cursor para elegir el primer candidato; Hanzhang Tongbian, entrenado por Qingjian, genera frases enteras directamente a partir del pinyin. Consulta [Frases, abreviaturas y corrección](https://qingjian.app/docs/input/sentence).
- **Frases y corrección**: entrada de frases completas, pinyin abreviado, corrección ortográfica y pinyin difuso.
- **Muchas formas de escribir**: pinyin completo, nueve esquemas de doble pinyin, zhuyin Dachen, Wubi y códigos auxiliares. Consulta [Esquemas de pinyin y pinyin difuso](https://qingjian.app/docs/input/fuzzy-and-shuangpin) y [Wubi y entrada mixta](https://qingjian.app/docs/input/wubi).
- **Aprende tus hábitos**: las palabras que eliges, las que creas y las combinaciones que usas a menudo suben de posición. Consulta [Hábitos de escritura](https://qingjian.app/docs/personalize/habits).
- **Del ordenador al móvil**: el texto y las imágenes copiados se sincronizan entre dispositivos de la misma red, sin pasar por ningún servidor. Consulta [Sincronizar el portapapeles en la red local](https://qingjian.app/docs/personalize/clipboard-sync).
- **Traducciones junto a los candidatos**: cada candidato puede llevar una traducción en inglés, japonés, español, vietnamita o alemán, o ninguna. Consulta [Traducciones junto a los candidatos](https://qingjian.app/docs/learning/translation).

## Descarga y primeros pasos

| Plataforma | Instalación |
|---|---|
| macOS 13+, Windows 10 / 11 | [Descarga el instalador](https://qingjian.app/download); los pasos están en [Instalación](https://qingjian.app/docs/getting-started/install) |
| Linux | Paquetes deb / rpm, AppImage o instalación desde el código fuente; los candidatos usan el panel de Fcitx5, IBus o Fcitx4. Consulta [Linux](https://qingjian.app/docs/platforms/linux) |
| Android 8.0+ | Versión preliminar. Descarga el APK arm64 en [GitHub Releases](https://github.com/qingjian-team/qingjian/releases/latest); para activarlo consulta [Android](https://qingjian.app/docs/platforms/android) y, para compilarlo desde el código fuente, [apps/android](../../apps/android/README.md) |

Lo que admite cada plataforma está en [Diferencias entre plataformas](https://qingjian.app/docs/platforms/differences). Tras instalarlo, selecciona Qingjian entre los métodos de entrada del sistema y empieza a escribir; si es la primera vez, empieza por [Tu primera entrada](https://qingjian.app/docs/getting-started/first-input).

**Canales oficiales de publicación**: por ahora solo son estos; un «Qingjian» de cualquier otro sitio no es una versión oficial.

- [La página de descargas del sitio web](https://qingjian.app/download)
- [GitHub Releases](https://github.com/qingjian-team/qingjian/releases)
- El enlace de Quark Drive que aparece en el registro de cambios de cada versión

Qingjian aún no está publicado en ningún gestor de paquetes.

## Datos y privacidad

- **Sin cuenta, sin telemetría, sin servidores propios.**
- La conversión de pinyin, el diccionario, los modelos locales y el aprendizaje de tus hábitos se ejecutan en tu dispositivo; el volumen escrito y el registro de vocabulario también se quedan en este equipo. El registro de entrada se puede desactivar o borrar en los ajustes.
- La búsqueda de actualizaciones pide la lista de versiones al sitio web y se puede desactivar en los ajustes.
- **Los servicios de IA están desactivados por defecto.** Si los activas, Qingjian envía tu entrada actual y el texto cercano directamente al proveedor que tú mismo configures, sin pasar por Qingjian; nunca se envía nada desde campos de contraseña.

Qué se envía por la red y qué se guarda en este equipo: consulta [Privacidad](https://qingjian.app/docs/help/privacy).

## Documentación, comentarios y cómo contribuir

- [Documentación de usuario](https://qingjian.app/docs): instalación, ajustes, entrada, desinstalación y preguntas frecuentes.
- [Informa de un problema o envía una sugerencia](https://github.com/qingjian-team/qingjian/issues/new/choose); también puedes unirte al [grupo de pruebas en QQ](https://qm.qq.com/q/jBvn2gGTxm).
- ¿Quieres contribuir? Empieza por la [documentación para desarrolladores](../) y la [guía de contribución](../contributing.md).

Qingjian es gratuito a través del [canal oficial](https://qingjian.app/download). El código se distribuye bajo la licencia [GPL-3.0-or-later](../../LICENSE); el nombre y el logotipo del proyecto no están cubiertos por la licencia del código. Los datos incluidos tienen sus propias fuentes y licencias; consulta la [lista de procedencia de datos](../design/landscape.md).

## Proyectos de la comunidad

Herramientas y recursos creados para Qingjian por desarrolladores de la comunidad. Los mantienen sus autores de forma independiente; el equipo de Qingjian no revisa su contenido.

| Proyecto | Descripción |
| --- | --- |
| [Skill de diccionarios de Qingjian](https://skillhub.cn/skills/user_7ce48f6f/qingjian-dict-skillhub) (SkillHub) | Permite que un agente de IA cree, amplíe y revise diccionarios de pinyin y Wubi para Qingjian. |
| [Colección de diccionarios de Qingjian](https://gitee.com/seaworld/qingjian-vocabulary-bank) | Diccionarios temáticos generados con la skill anterior (matemáticas, física, ingeniería mecánica, materiales, jerga de internet y más); se importan directamente desde «Diccionarios → Importar diccionario» en los ajustes. |

¿Has creado algo basado en Qingjian? [Abre un issue](https://github.com/qingjian-team/qingjian/issues/new/choose) y cuéntanoslo.

## Star History

<p align="center">
  <a href="https://www.star-history.com/#qingjian-team/qingjian&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=qingjian-team/qingjian&type=Date&theme=dark">
      <img src="https://api.star-history.com/svg?repos=qingjian-team/qingjian&type=Date" alt="Evolución de estrellas de Qingjian en GitHub" width="600">
    </picture>
  </a>
</p>
