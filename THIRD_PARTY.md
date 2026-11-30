# Third-party material

The [Apache-2.0 license](LICENSE) covers original project code. It does not
replace the licenses or trademark rights attached to third-party material.

## Included source and design

- **shadcn/ui:** `srava/surface/app/src/components/ui/` contains components
  from the shadcn/ui `radix-vega` registry. Copyright (c) 2023 shadcn.
  The MIT terms are preserved in the adjacent
  [LICENSE.txt](srava/surface/app/src/components/ui/LICENSE.txt).
  [Upstream source](https://github.com/shadcn-ui/ui).
- **Obra Community design:** the design system in
  `srava/surface/app/src/design/design-system.json` is based on the Obra
  shadcn/ui Kit, Community edition 2.0, Nova style, by Obra Studio BV.
  The derived design material retains
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
  Changes include re-theming to srava tokens, resolving token aliases and
  omitting unused palette values. The generated design-system stylesheet
  carries the derived design into the interface.
  [Source and Community license](https://shadcn.obra.studio/license#11-community-edition-license).

## Fonts

The bundled fonts retain SIL Open Font License 1.1 terms and their notices:

- [Geist Mono](srava/surface/app/src/design/fonts/geist-mono.LICENSE.txt):
  Copyright 2024 The Geist Project Authors.
- [Source Sans 3](srava/surface/app/src/design/fonts/source-sans-3.LICENSE.txt):
  Copyright 2010–2020 Adobe, with Reserved Font Name 'Source'.

## Logos and icons

The project's maintainers created the SVG artwork in
`srava/surface/app/src/design/logos/` and the launcher icons in
`srava/launcher/srava/icons/`.

Figma, Gmail, Google Sheets and Google Slides are third-party names and
marks used in that artwork. They belong to their respective owners;
their inclusion does not imply endorsement. The project's license does
not grant rights to those third-party trademarks.

## Separately downloaded software

The speech model is downloaded at runtime, not committed to this repository.
It is the English Whisper base model in ggml format; the
[pinned model card](https://huggingface.co/ggerganov/whisper.cpp/blob/5359861c739e955e79d9a303bcbc70fb988958b1/README.md)
declares MIT licensing. Review and preserve its notices if redistributing
the model in a future package.

bento downloads agents separately. Their licenses, account requirements and
provider terms remain their own; the project's Apache license does not
relicense them.

## Dependencies

Rust and JavaScript dependencies retain their upstream licenses. The Cargo
and npm lockfiles identify pinned versions; package metadata alone is not a
complete attribution bundle. Binary distribution requires a separate review
of the material actually shipped and delivery of its required notices.
