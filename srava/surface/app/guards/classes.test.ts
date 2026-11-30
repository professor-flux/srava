import { describe, expect, it } from "vitest"
import { classesOf, extract, isArbitraryValue, utilityOf } from "./classes.ts"

const texts = (source: string) => extract("x.tsx", source).uses.map((u) => u.text)

describe("extract", () => {
  it("reads a className string and a cn() call", () => {
    expect(texts(`<div className="flex bg-red-500" /> ; cn("a", ok && "b", x ? "c" : "d")`)).toEqual([
      "flex bg-red-500", "a", "b", "c", "d",
    ])
  })

  it("reads cva's base and variants, never its defaultVariants", () => {
    const source = `cva("base", { variants: { size: { sm: "h-8", lg: "h-10" } },
      compoundVariants: [{ size: "sm", class: "px-2" }],
      defaultVariants: { size: "sm" } })`
    expect(texts(source)).toEqual(["base", "h-8", "h-10", "px-2"])
  })

  it("resolves a same-file constant, and leaves a prop to where it is written", () => {
    expect(texts(`const t = "truncate"; <p className={cn(t, className)} />`)).toEqual(["truncate"])
  })

  it("reads an object's className, as the icon sizes do", () => {
    expect(texts(`export const icon = { className: "size-4", strokeWidth: 1.5 }`)).toEqual(["size-4"])
  })

  it("reports a class built from pieces", () => {
    const { dynamic } = extract("x.tsx", "<div className={`bg-${tone}`} /> ; cn(\"p-\" + n)")
    expect(dynamic.map((d) => d.snippet)).toEqual(["`bg-${tone}`", '"p-" + n'])
  })

  describe("a class the reader cannot see is reported, never skipped", () => {
    const snippets = (source: string) => extract("x.tsx", source).dynamic.map((d) => d.snippet)

    it("an imported name", () => {
      expect(snippets(`import { panel } from "./looks"; <div className={panel} />`)).toEqual(["panel"])
    })
    it("a member other than className", () => {
      expect(snippets(`import * as looks from "./looks"; <div className={looks.panel} />`)).toEqual(["looks.panel"])
    })
    it("an element access", () => {
      expect(snippets(`import * as looks from "./looks"; <div className={looks["panel"]} />`)).toEqual([`looks["panel"]`])
    })
    it("a call other than cn, clsx or a cva-built function", () => {
      expect(snippets(`import { other } from "./looks"; <div className={other()} />`)).toEqual(["other()"])
    })
    it("a prop other than className", () => {
      expect(snippets(`function F({ tone }) { return <div className={tone} /> }`)).toEqual(["tone"])
      expect(snippets(`import { cn } from "@/lib/utils"; function F({ look }) { return <div className={cn("flex", look)} /> }`)).toEqual(["look"])
      expect(snippets(`function F(tone) { return <div className={tone} /> }`)).toEqual(["tone"])
    })
    it("the className of an object from elsewhere", () => {
      expect(snippets(`import { looks } from "./looks"; <X className={looks.className} />`)).toEqual(["looks.className"])
    })
    it("a rest parameter passed through, outside the function that is cn", () => {
      expect(snippets(`function join(...inputs) { return clsx(inputs) }`)).toEqual(["inputs"])
      expect(snippets(`const join = (...inputs) => cn(inputs)`)).toEqual(["inputs"])
    })
    it("a positional parameter named className, whose caller is not a JSX attribute", () => {
      const source = `const paint = (className: string) => <div className={className} />; paint("bg-[#f00] rounded-2xl")`
      expect(snippets(source)).toEqual(["className"])
    })
    it("the className of a same-file variable that is not an object literal", () => {
      expect(snippets(`function B(props) { const o = props.look; return <div className={o.className} /> }`)).toEqual(["o.className"])
    })
    it("the className of a callback's parameter over an imported array", () => {
      const source = `import { LOOKS } from "./looks"; LOOKS.map((l) => <div className={l.className} />)`
      expect(snippets(source)).toEqual(["l.className"])
    })
    it("a cn that is not the one in @/lib/utils", () => {
      expect(snippets(`const cn = () => "bg-[#f00] text-[13px]"; <div className={cn("flex")} />`)).toEqual([`cn("flex")`])
      expect(snippets(`import { cn } from "./mine"; <div className={cn("flex")} />`)).toEqual([`cn("flex")`])
    })
  })

  describe("a class checked where it is written stays unflagged", () => {
    const snippets = (source: string) => extract("x.tsx", source).dynamic.map((d) => d.snippet)

    it("a call to a same-file cva constant", () => {
      expect(snippets(`const v = cva("flex"); <div className={v({ size: "sm" })} />`)).toEqual([])
    })
    it("a call to an imported shadcn variants function", () => {
      const source = `import { cn } from "@/lib/utils"; import { buttonVariants } from "@/components/ui/button"; <a className={cn(buttonVariants({ variant: "ghost" }))} />`
      expect(snippets(source)).toEqual([])
    })
    it("a destructured className prop", () => {
      expect(snippets(`import { cn } from "@/lib/utils"; function Card({ className, ...props }) { return <div className={cn("flex", className)} /> }`)).toEqual([])
    })
    it("an object's className passed along", () => {
      expect(snippets(`import { icon } from "@/design/icon"; <X className={icon.className} />`)).toEqual([])
    })
    it("a className prop renamed as it is destructured", () => {
      expect(snippets(`import { cn } from "@/lib/utils"; function Card({ className: given }) { return <div className={cn("flex", given)} /> }`)).toEqual([])
    })
    it("a props object's className", () => {
      expect(snippets(`function Card(props) { return <div className={props.className} /> }`)).toEqual([])
    })
    it("a same-file object's className", () => {
      expect(snippets(`const o = { className: "size-4" }; <X className={o.className} />`)).toEqual([])
    })
    it("a cn imported from @/lib/utils", () => {
      expect(snippets(`import { cn } from "@/lib/utils"; <div className={cn("flex")} />`)).toEqual([])
    })
    it("a component's props, by any PascalCase function form", () => {
      expect(snippets(`const Card = (props) => <div className={props.className} />`)).toEqual([])
      expect(snippets(`const Card = function (props) { return <div className={props.className} /> }`)).toEqual([])
    })
    it("the definition of cn in src/lib/utils.ts, where classes are merged rather than written", () => {
      const inUtils = (source: string) => extract("src/lib/utils.ts", source).dynamic.map((d) => d.snippet)
      expect(inUtils(`export function cn(...inputs) { return twMerge(clsx(inputs)) }`)).toEqual([])
      expect(inUtils(`export const cn = (...inputs) => twMerge(clsx(inputs))`)).toEqual([])
    })
  })

  it("resolves a shadowed constant to its inner binding", () => {
    const source = `const t = "outer-class"; function F() { const t = "inner-class"; return <p className={t} /> }`
    expect(texts(source)).toEqual(["inner-class"])
    const later = `const t = "outer-class"; <p className={t} />; function G() { const t = "inner-class"; return t }`
    expect(texts(later)).toEqual(["outer-class"])
  })

  it("gives each use its line", () => {
    expect(extract("x.tsx", `\n\n<div className="flex" />`).uses[0]?.line).toBe(3)
  })
})

describe("a class's parts", () => {
  it("splits on whitespace", () => {
    expect(classesOf("  flex\n p-2  ")).toEqual(["flex", "p-2"])
  })
  it("finds the utility past its variants", () => {
    expect(utilityOf("data-[state=open]:hover:!bg-primary")).toBe("bg-primary")
    expect(utilityOf("-translate-y-1")).toBe("translate-y-1")
    expect(utilityOf("[&_svg]:size-4")).toBe("size-4")
  })
  it("tells a hand-written value from a bracketed condition", () => {
    expect(isArbitraryValue("p-[10px]")).toBe(true)
    expect(isArbitraryValue("bg-(--ds-neutral-25)")).toBe(true)
    expect(isArbitraryValue("data-[state=open]:bg-primary")).toBe(false)
    expect(isArbitraryValue("[&_svg]:size-4")).toBe(false)
  })
})
