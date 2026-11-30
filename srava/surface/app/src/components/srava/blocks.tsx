// A reply, finished or still streaming, as the blocks the parser found —
// on the answer card or in a conversation's pane, each set as it is set
// there. Text only: a block cannot express markup
// (surfaces::answer::markdown), and nothing here makes a link of anything.
//
// shadcn ships no component for prose. On the card each block takes the
// classes shadcn's Typography page gives its element
// (https://ui.shadcn.com/docs/components/typography); in the pane it is set
// as the design's `Chat pane` sets a reply: the pane's small text on its own
// line height, blocks a step apart, and a list's items closer still. A
// table is shadcn's `Table`, a note an `Alert`, a code block a muted `Item`
// with its copy button in `ItemActions`.
import { cva, type VariantProps } from "class-variance-authority"
import { Check, Copy as CopyIcon } from "lucide-react"
import { type ComponentProps, useEffect, useState } from "react"
import type { Block, Span } from "@/bindings"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Item, ItemActions, ItemContent } from "@/components/ui/item"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { ms } from "@/design/token"
import { cn } from "@/lib/utils"

// Text is kept as it was written: line breaks held, long words broken.
const para = cva("break-words whitespace-pre-wrap", {
  variants: { on: { card: "leading-7 [&:not(:first-child)]:mt-6", pane: "leading-5 [&:not(:first-child)]:mt-2" } },
  defaultVariants: { on: "card" },
})

// `first:mt-0` is the Typography page's own h2 idiom, used so a block that
// opens a reply does not start with a gap.
const heading = cva("font-semibold break-words whitespace-pre-wrap first:mt-0", {
  variants: { on: { card: "mt-8 scroll-m-20 text-lg", pane: "mt-4 text-base" } },
  defaultVariants: { on: "card" },
})

const list = cva("first:mt-0", {
  variants: {
    on: { card: "my-6 ml-6 [&>li]:mt-2", pane: "mt-2 ml-4 [&>li]:pb-0.5 [&>li]:leading-5 [&>li:not(:first-child)]:mt-1" },
    ordered: { true: "list-decimal", false: "list-disc" },
  },
  defaultVariants: { on: "card" },
})

// Around every block that stands apart from the text: a table, a code
// block, a note.
const apart = cva("w-full overflow-y-auto first:mt-0", {
  variants: { on: { card: "my-6", pane: "mt-2" } },
  defaultVariants: { on: "card" },
})

type On = NonNullable<VariantProps<typeof para>["on"]>

/** A paragraph of plain words, set as a reply's are: a message the card
 *  shows that is not a reply. */
export function Para({ on, className, ...props }: ComponentProps<"p"> & { on?: On }) {
  return <p className={cn(para({ on }), className)} {...props} />
}

// A run of text, set as it was marked. Every branch is a text child: React
// sets it as text, so a span can no more carry markup than a block can.
function Spans({ spans }: { spans: Span[] }) {
  return spans.map((span, i) => {
    const key = `${i}`
    switch (span.span) {
      case "strong":
        return <strong key={key}>{span.text}</strong>
      case "emph":
        return <em key={key}>{span.text}</em>
      case "code":
        return (
          <code key={key} className="relative rounded-sm bg-muted px-1 py-0.5 font-mono text-sm font-semibold">
            {span.text}
          </code>
        )
      case "link":
        // Its words, then where it goes, as text to read and copy.
        return (
          <span key={key} data-span="link">
            {span.text} <span className="break-all">({span.url})</span>
          </span>
        )
      case "text":
        return span.text
      default:
        // A span kind this build does not know is still shown.
        return JSON.stringify(span)
    }
  })
}

// Puts on the pasteboard the text Rust said a copy of this block takes
// (`copy`): whether a block has one, and what it holds, are not the page's to
// decide. A check says it landed; a copy that failed changes nothing.
function Copy({ text, what, className }: { text: string; what: string; className?: string }) {
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const done = setTimeout(() => setCopied(false), ms("--copied-linger"))
    return () => clearTimeout(done)
  }, [copied])
  return (
    <Button
      data-copy
      variant="ghost"
      size="icon-xs"
      aria-label={copied ? "Copied" : `Copy ${what}`}
      className={className}
      onClick={() => navigator.clipboard.writeText(text).then(() => setCopied(true), () => {})}
    >
      {copied ? <Check /> : <CopyIcon />}
    </Button>
  )
}

export function Blocks({ blocks, face = "finished", on = "card" }: { blocks: Block[]; face?: "finished" | "reply"; on?: On }) {
  return (
    <div data-face={face} className="min-w-0">
      {blocks.map((block, i) => {
        const key = `${i}`
        switch (block.block) {
          case "heading":
            return (
              <h4 key={key} className={heading({ on })}>
                <Spans spans={block.spans} />
              </h4>
            )
          case "list": {
            const List = block.ordered ? "ol" : "ul"
            return (
              <List key={key} className={list({ on, ordered: block.ordered })}>
                {block.items.map((spans, at) => (
                  <li key={`${at}`} className="break-words">
                    <Spans spans={spans} />
                  </li>
                ))}
              </List>
            )
          }
          case "code":
            // A muted Item holds the code and, beside it, its copy.
            return (
              <div key={key} className={apart({ on })}>
                <Item variant="muted" size="sm">
                  <ItemContent className="min-w-0">
                    <pre data-block="code" className="overflow-x-auto whitespace-pre-wrap break-words">
                      {block.text}
                    </pre>
                  </ItemContent>
                  {typeof block.copy === "string" && (
                    <ItemActions className="self-start">
                      <Copy text={block.copy} what="code" />
                    </ItemActions>
                  )}
                </Item>
              </div>
            )
          case "note":
            return (
              <div key={key} className={apart({ on })}>
                <Alert>
                  <AlertDescription>
                    <Spans spans={block.spans} />
                  </AlertDescription>
                </Alert>
              </div>
            )
          case "table":
            // The copy button sits in the header's corner.
            return (
              <div key={key} className={cn("relative", apart({ on }))}>
                <Table data-block="table">
                  <TableHeader>
                    <TableRow>
                      {block.header.map((cell, at) => (
                        <TableHead key={`${at}`}>
                          <Spans spans={cell} />
                        </TableHead>
                      ))}
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {block.rows.map((row, at) => (
                      <TableRow key={`${at}`}>
                        {row.map((cell, c) => (
                          <TableCell key={`${c}`}>
                            <Spans spans={cell} />
                          </TableCell>
                        ))}
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
                {typeof block.copy === "string" && <Copy text={block.copy} what="table" className="absolute top-1 right-1" />}
              </div>
            )
          case "para":
            return (
              <p key={key} data-block="para" className={para({ on })}>
                <Spans spans={block.spans} />
              </p>
            )
          default:
            // A block kind this build does not know is still shown.
            return (
              <p key={key} data-block="para" className={para({ on })}>
                {JSON.stringify(block)}
              </p>
            )
        }
      })}
    </div>
  )
}
