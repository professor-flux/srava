// Reads every class a source file writes: what `className=`, `cn()`,
// `clsx()` and `cva()` are given, and an object's `className`. A class
// this reader cannot read here — built from pieces, or reached through a
// name, member or call it cannot follow — is reported apart: no reader,
// Tailwind's included, can know what it becomes.
import ts from "typescript"

export type ClassUse = { file: string; line: number; text: string }
export type Dynamic = { file: string; line: number; snippet: string }
export type Extracted = { uses: ClassUse[]; dynamic: Dynamic[] }

const JOINERS = new Set(["cn", "clsx"])

export function extract(file: string, source: string): Extracted {
  const sf = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX)
  const uses: ClassUse[] = []
  const dynamic: Dynamic[] = []
  const line = (n: ts.Node) => sf.getLineAndCharacterOfPosition(n.getStart(sf)).line + 1

  // Names resolve by scope, through the checker, so a shadowed name reads
  // the binding it actually refers to.
  const host = ts.createCompilerHost({})
  const program = ts.createProgram({
    rootNames: [file],
    options: { noLib: true, noResolve: true, types: [], jsx: ts.JsxEmit.Preserve },
    host: { ...host, getSourceFile: (name) => (name === file ? sf : undefined), fileExists: (name) => name === file },
  })
  const checker = program.getTypeChecker()
  const declarationOf = (id: ts.Identifier): ts.Declaration | undefined => checker.getSymbolAtLocation(id)?.declarations?.[0]

  /** The function that is `cn` itself, in `src/lib/utils.ts` — `function cn`
   *  or `const cn = …`: where classes are merged, not written, so its
   *  parameters carry the classes of its callers, each read where the
   *  caller writes it. A `cn` anywhere else is any function. */
  const isCnDefinition = (f: ts.Node): boolean => {
    if (!/(^|\/)src\/lib\/utils\.ts$/.test(file)) return false
    if (ts.isFunctionDeclaration(f)) return f.name?.text === "cn"
    if (!ts.isFunctionExpression(f) && !ts.isArrowFunction(f)) return false
    const v = f.parent
    return ts.isVariableDeclaration(v) && ts.isIdentifier(v.name) && v.name.text === "cn"
  }
  /** `cn`, the one imported from `@/lib/utils`. */
  const isCn = (id: ts.Identifier): boolean => {
    const d = declarationOf(id)
    if (!d || !ts.isImportSpecifier(d) || (d.propertyName ?? d.name).text !== "cn") return false
    const spec = d.parent.parent.parent.moduleSpecifier
    return ts.isStringLiteral(spec) && spec.text === "@/lib/utils"
  }
  /** What is destructured out of a parameter's `className`: its caller
   *  writes it as a `className`, where it is read. A parameter of the
   *  function that is `cn` is the same. Any other parameter, a positional
   *  `className` included, carries what this reader cannot see. */
  const isClassNameParameter = (d: ts.Node): boolean => {
    if (ts.isParameter(d)) return isCnDefinition(d.parent)
    if (!ts.isBindingElement(d)) return false
    const key = d.propertyName ?? d.name
    if (!ts.isIdentifier(key) || key.text !== "className") return false
    let n: ts.Node = d
    while (ts.isBindingElement(n) || ts.isObjectBindingPattern(n) || ts.isArrayBindingPattern(n)) n = n.parent
    return ts.isParameter(n)
  }
  /** A PascalCase function's name: `function Card`, or `const Card = …`. */
  const isComponent = (f: ts.Node): boolean => {
    let name: ts.Node | undefined
    if (ts.isFunctionDeclaration(f)) name = f.name
    else if ((ts.isFunctionExpression(f) || ts.isArrowFunction(f)) && ts.isVariableDeclaration(f.parent)) name = f.parent.name
    else if (ts.isFunctionExpression(f)) name = f.name
    return !!name && ts.isIdentifier(name) && /^[A-Z]/.test(name.text)
  }
  /** An object whose `className` is read where the object is written: an
   *  object literal in this file, a component's props (its caller writes
   *  `className`), or the design system's (`@/design/*`). */
  const isReadObject = (e: ts.Expression): boolean => {
    if (!ts.isIdentifier(e)) return false
    const d = declarationOf(e)
    if (!d) return false
    if (ts.isVariableDeclaration(d)) return !!d.initializer && ts.isObjectLiteralExpression(d.initializer)
    if (ts.isParameter(d)) return isComponent(d.parent) && d.parent.parameters[0] === d
    if (!ts.isImportSpecifier(d)) return false
    const spec = d.parent.parent.parent.moduleSpecifier
    return ts.isStringLiteral(spec) && spec.text.startsWith("@/design/")
  }
  const isCvaCall = (e: ts.Expression | undefined): boolean =>
    !!e && ts.isCallExpression(e) && ts.isIdentifier(e.expression) && e.expression.text === "cva"
  /** shadcn's `*Variants`, imported from a component: read by its own `cva()`. */
  const isComponentImport = (d: ts.Declaration): boolean => {
    if (!ts.isImportSpecifier(d)) return false
    const spec = d.parent.parent.parent.moduleSpecifier
    return ts.isStringLiteral(spec) && spec.text.startsWith("@/components/")
  }
  /** cn/clsx (their arguments are read where the call is) or a cva-built function. */
  const isReadCall = (e: ts.CallExpression): boolean => {
    if (!ts.isIdentifier(e.expression)) return false
    if (e.expression.text === "cva" || isCn(e.expression)) return true
    if (e.expression.text === "clsx") return true
    const d = declarationOf(e.expression)
    if (!d) return false
    return (ts.isVariableDeclaration(d) && isCvaCall(d.initializer)) || isComponentImport(d)
  }

  const resolving = new Set<ts.Node>()
  const value = (e: ts.Expression): void => {
    const unread = () => dynamic.push({ file, line: line(e), snippet: e.getText(sf) })
    if (ts.isStringLiteral(e) || ts.isNoSubstitutionTemplateLiteral(e)) {
      uses.push({ file, line: line(e), text: e.text })
    } else if (ts.isTemplateExpression(e) || (ts.isBinaryExpression(e) && e.operatorToken.kind === ts.SyntaxKind.PlusToken)) {
      unread()
    } else if (ts.isParenthesizedExpression(e) || ts.isAsExpression(e) || ts.isSatisfiesExpression(e) || ts.isNonNullExpression(e)) {
      value(e.expression)
    } else if (ts.isConditionalExpression(e)) {
      value(e.whenTrue)
      value(e.whenFalse)
    } else if (ts.isBinaryExpression(e)) {
      const op = e.operatorToken.kind
      if (op === ts.SyntaxKind.BarBarToken || op === ts.SyntaxKind.QuestionQuestionToken) value(e.left)
      if (op === ts.SyntaxKind.AmpersandAmpersandToken || op === ts.SyntaxKind.BarBarToken || op === ts.SyntaxKind.QuestionQuestionToken) {
        value(e.right)
      } else unread()
    } else if (ts.isArrayLiteralExpression(e)) {
      for (const el of e.elements) value(el)
    } else if (ts.isObjectLiteralExpression(e)) {
      // clsx's object form: each key is a class, its value a condition.
      for (const p of e.properties) {
        if (ts.isPropertyAssignment(p) && (ts.isStringLiteral(p.name) || ts.isIdentifier(p.name))) {
          uses.push({ file, line: line(p.name), text: p.name.text })
        } else unread()
      }
    } else if (ts.isIdentifier(e)) {
      // A same-file constant is read where it is defined; a `className`
      // parameter is checked where its caller writes it; any other name —
      // another prop included — is unread.
      if (e.text === "undefined") return
      const d = declarationOf(e)
      if (d && ts.isVariableDeclaration(d) && d.initializer) {
        if (resolving.has(d)) return
        resolving.add(d)
        value(d.initializer)
        resolving.delete(d)
      } else if (!d || !isClassNameParameter(d)) unread()
    } else if (ts.isPropertyAccessExpression(e)) {
      // An object's `className` is read where the object is written.
      if (e.name.text !== "className" || !isReadObject(e.expression)) unread()
    } else if (ts.isCallExpression(e)) {
      if (!isReadCall(e)) unread()
    } else if (
      e.kind !== ts.SyntaxKind.NullKeyword && e.kind !== ts.SyntaxKind.TrueKeyword && e.kind !== ts.SyntaxKind.FalseKeyword
    ) {
      unread()
    }
  }

  const variantsOf = (config: ts.ObjectLiteralExpression): void => {
    for (const p of config.properties) {
      if (!ts.isPropertyAssignment(p) || !ts.isIdentifier(p.name)) continue
      if (p.name.text === "variants" && ts.isObjectLiteralExpression(p.initializer)) {
        for (const group of p.initializer.properties) {
          if (ts.isPropertyAssignment(group) && ts.isObjectLiteralExpression(group.initializer)) {
            for (const option of group.initializer.properties) {
              if (ts.isPropertyAssignment(option)) value(option.initializer)
            }
          }
        }
      } else if (p.name.text === "compoundVariants" && ts.isArrayLiteralExpression(p.initializer)) {
        for (const compound of p.initializer.elements) {
          if (!ts.isObjectLiteralExpression(compound)) continue
          for (const q of compound.properties) {
            if (ts.isPropertyAssignment(q) && ts.isIdentifier(q.name) && (q.name.text === "class" || q.name.text === "className")) {
              value(q.initializer)
            }
          }
        }
      }
      // defaultVariants names options, not classes.
    }
  }

  const visit = (n: ts.Node): void => {
    if (ts.isJsxAttribute(n) && n.name.getText(sf) === "className" && n.initializer) {
      if (ts.isStringLiteral(n.initializer)) value(n.initializer)
      else if (ts.isJsxExpression(n.initializer) && n.initializer.expression) value(n.initializer.expression)
    } else if (ts.isCallExpression(n) && ts.isIdentifier(n.expression)) {
      const callee = n.expression.text
      if (JOINERS.has(callee)) for (const arg of n.arguments) value(arg)
      if (callee === "cva") {
        const [base, config] = n.arguments
        if (base) value(base)
        if (config && ts.isObjectLiteralExpression(config)) variantsOf(config)
      }
    } else if (ts.isPropertyAssignment(n) && ts.isIdentifier(n.name) && n.name.text === "className") {
      value(n.initializer)
    }
    ts.forEachChild(n, visit)
  }
  visit(sf)
  return { uses, dynamic }
}

export const classesOf = (text: string): string[] => text.split(/\s+/).filter(Boolean)

/** The class past its variants: what follows the last `:` outside brackets. */
export function utilityOf(cls: string): string {
  let depth = 0
  let start = 0
  for (let i = 0; i < cls.length; i++) {
    const c = cls[i]
    if (c === "[" || c === "(") depth++
    else if (c === "]" || c === ")") depth--
    else if (c === ":" && depth === 0) start = i + 1
  }
  return cls.slice(start).replace(/^!/, "").replace(/!$/, "").replace(/^-/, "")
}

/** A hand-written value — brackets or parentheses in the utility itself. */
export const isArbitraryValue = (cls: string): boolean => /[[(]/.test(utilityOf(cls))
