// Speaking to the host through a surface's own command. Every post is
// numbered from one, so the host can drop one a later post of its kind
// overtook. Fire and forget: nothing a surface says has an answer.
export function speaker<S extends { kind: string }>(
  command: (seq: number, said: S) => Promise<unknown>,
) {
  let seq = 0
  return (said: S) => {
    seq += 1
    command(seq, said).catch((error: unknown) =>
      console.error(`srava: the host refused a ${said.kind} post`, error),
    )
  }
}
