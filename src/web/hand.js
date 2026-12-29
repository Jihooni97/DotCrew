// Runs in the page beside a chat when a session reads or uses it. Gives back JSON. The page sees and could change all of
// this, so nothing here is a secret, and what it says is never more than the words of the page.
(function (ask) {
  const own = Symbol.for('dotcrew hand')
  const kept = window[own] || (window[own] = { all: [], mark: null, at: null })
  const whole = (s) => String(s).replace(/[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(^|[^\uD800-\uDBFF])[\uDC00-\uDFFF]/g, '$1')
  const answer = (o) => JSON.stringify(o)
  const failed = (text) => answer({ state: 'failed', text })
  // The person has allowed one site, and the page may have gone to another one by now.
  if (location.protocol + '//' + location.host !== ask.site) return answer({ state: 'elsewhere' })

  const line = (s) => String(s || '').replace(/\s+/g, ' ').trim()
  const short = (s, n) => (line(s).length > n ? line(s).slice(0, n) + '…' : line(s))
  const NATIVE = 'a[href],button,input:not([type=hidden]),textarea,select,summary,[contenteditable=""],[contenteditable=true]'
  const ROLES = ['button', 'link', 'checkbox', 'radio', 'switch', 'tab', 'menuitem', 'option', 'combobox', 'textbox', 'searchbox']
  const USED = NATIVE + ',[onclick],' + ROLES.map((r) => '[role=' + r + ']').join(',')

  const style = (el) => el.ownerDocument.defaultView.getComputedStyle(el)
  const isDrawn = (el) => !el.checkVisibility || el.checkVisibility()
  const isSecret = (el) => {
    if (el.tagName !== 'INPUT' && el.tagName !== 'TEXTAREA') return false
    const words = [el.name, el.id, el.getAttribute('aria-label'), el.placeholder].join(' ')
    return (
      el.type === 'password' ||
      /(^|\s)(cc-|one-time-code|current-password|new-password)/.test(el.autocomplete || '') ||
      /passw|card.?(num|no\b)|\bcvc|\bcvv|\bssn\b|security.?code|비밀번호|카드\s*번호|주민|인증\s*번호/i.test(words)
    )
  }
  const nameOf = (el) => {
    const by = (el.getAttribute('aria-labelledby') || '').split(/\s+/).map((id) => id && el.getRootNode().getElementById && el.getRootNode().getElementById(id))
    const isButton = el.tagName === 'INPUT' && /^(submit|button|reset|image)$/.test(el.type)
    const isField = /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName)
    const picture = el.querySelector && el.querySelector('img[alt],svg title')
    const all = [
      el.getAttribute('aria-label'),
      by.map((b) => (b ? b.textContent : '')).join(' '),
      isButton ? el.value || el.alt : '',
      isField && el.labels ? [...el.labels].map((l) => l.innerText).join(' ') : '',
      isField ? el.placeholder : el.innerText,
      el.title,
      picture ? picture.alt || picture.textContent : '',
      isField ? el.name : '',
    ]
    return short(all.find((s) => line(s)) || '', 160)
  }
  const kindOf = (el) => {
    const role = el.getAttribute('role')
    if (el.tagName === 'A') return 'link'
    if (el.tagName === 'SELECT') return 'choice'
    if (el.tagName === 'TEXTAREA' || el.isContentEditable) return 'field'
    if (el.tagName === 'INPUT') {
      if (/^(submit|button|reset|image)$/.test(el.type)) return 'button'
      return /^(checkbox|radio|file)$/.test(el.type) ? el.type : 'field'
    }
    return ROLES.includes(role) ? role : 'button'
  }
  const tell = (el, n) => {
    const kind = kindOf(el)
    const name = nameOf(el)
    let text = '[' + n + '] ' + kind + (name ? ' "' + name + '"' : '')
    if (isSecret(el)) text += ' (secret: only the person fills this in)'
    else if (kind === 'field') text += ' = "' + short(el.isContentEditable ? el.innerText : el.value, 200) + '"'
    if (kind === 'checkbox' || kind === 'radio' || kind === 'switch') text += (el.checked || el.getAttribute('aria-checked') === 'true') ? ' (on)' : ' (off)'
    if (kind === 'choice') {
      const options = [...el.options].map((o) => short(o.text, 40))
      text += ' = "' + short(el.selectedOptions[0] ? el.selectedOptions[0].text : '', 60) + '" of: ' + options.slice(0, 30).join(', ') + (options.length > 30 ? ', …' : '')
    }
    if (el.disabled || el.getAttribute('aria-disabled') === 'true') text += ' (disabled)'
    return text
  }

  function read() {
    kept.all = []
    let text = ''
    let left = 60000
    const add = (s) => {
      if (/\s$/.test(text) || text === '') s = s.replace(/^\s+/, '')
      text += s
    }
    const newLine = () => {
      text = text.replace(/ +$/, '')
      if (text && !text.endsWith('\n')) text += '\n'
    }
    const kids = (node) => {
      for (const kid of node.childNodes) walk(kid)
    }
    function walk(node) {
      if (left-- < 0) return
      if (node.nodeType === 3) {
        const words = node.data.replace(/\s+/g, ' ')
        const over = node.parentElement
        // Words that nobody can see are not for Claude either.
        if (words && !(words === ' ' && !text) && !(over && over.checkVisibility && !over.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true }))) add(words)
        return
      }
      if (node.nodeType !== 1 || node === kept.mark) return
      const el = node
      const tag = el.tagName.toUpperCase()
      if (/^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|HEAD|OBJECT|EMBED|CANVAS)$/.test(tag)) return
      if (tag === 'SLOT' && el.assignedNodes({ flatten: true }).length) return el.assignedNodes({ flatten: true }).forEach(walk)
      const look = style(el)
      if (look.display !== 'contents' && !isDrawn(el)) return
      const isBlock = !/^(inline|contents|none)/.test(look.display)
      const isPointer = look.cursor === 'pointer' && !(el.parentElement && style(el.parentElement).cursor === 'pointer')
      const isUsed = (el.matches(USED) || (isPointer && tag !== 'LABEL')) && look.visibility !== 'hidden'
      if (isBlock) newLine()
      if (isUsed) {
        kept.all.push(el)
        // Something with more to use inside is told piece by piece.
        const holds = !el.matches(NATIVE) && el.querySelector(USED)
        if (text && !/\s$/.test(text)) text += ' '
        add((holds ? '[' + kept.all.length + '] area:' : tell(el, kept.all.length)) + ' ')
        if (holds) kids(el)
      } else if (tag === 'IFRAME' || tag === 'FRAME') {
        let inside = null
        try {
          inside = el.contentDocument && el.contentDocument.body
        } catch {
          // Another site.
        }
        if (inside) kids(inside)
        else add('(a frame of another site) ')
      } else if (tag === 'IMG') {
        if (line(el.alt)) add('(picture: ' + short(el.alt, 160) + ') ')
      } else if (tag !== 'SVG') {
        if (/^H[1-6]$/.test(tag)) add('#'.repeat(Number(tag[1])) + ' ')
        if (tag === 'LI') add('- ')
        kids(el.shadowRoot || el)
        if (tag === 'TD' || tag === 'TH') text += ' | '
      }
      if (isBlock || tag === 'BR') newLine()
    }
    if (document.body) walk(document.body)
    text = whole(text.replace(/\n{3,}/g, '\n\n').trim())
    const from = Math.min(ask.from || 0, text.length)
    const end = Math.min(from + ask.most, text.length)
    let part = whole(text.slice(from, end))
    if (end < text.length) part += '\n\n(' + (text.length - end) + ' more characters. Go on with read_page from ' + end + ')'
    return answer({ state: 'done', text: part || '(The page has no text)', title: whole(document.title) })
  }

  // Shows the person where Claude is at work.
  function point(x, y) {
    if (!kept.mark || !kept.mark.isConnected) {
      kept.mark = document.createElement('div')
      kept.mark.setAttribute('aria-hidden', 'true')
      kept.mark.style.cssText = 'all:initial;position:fixed;left:0;top:0;width:0;height:0;z-index:2147483647;pointer-events:none;transition:transform .3s ease-out,opacity .3s'
      const rows = ['1', '11', '121', '1221', '12221', '122221', '1222221', '12222221', '122221111', '1221221', '121 1221', '11  1221', '     11']
      const dots = rows.flatMap((row, i) => [...row].map((c, j) => (c === ' ' ? '' : '<rect x="' + j + '" y="' + i + '" width="1.05" height="1.05" fill="' + (c === '1' ? '#1d1712' : '#ffc857') + '"/>')))
      const inside = kept.mark.attachShadow({ mode: 'closed' })
      const picture = new DOMParser().parseFromString('<svg xmlns="http://www.w3.org/2000/svg" width="27" height="39" viewBox="0 0 9 13" shape-rendering="crispEdges">' + dots.join('') + '</svg>', 'image/svg+xml')
      inside.appendChild(document.importNode(picture.documentElement, true))
      const [a, b] = kept.at || [innerWidth / 2, innerHeight / 2]
      kept.mark.style.transform = 'translate(' + a + 'px,' + b + 'px)'
      document.documentElement.appendChild(kept.mark)
      kept.mark.getBoundingClientRect()
    }
    kept.at = [x, y]
    kept.mark.style.opacity = '1'
    kept.mark.style.transform = 'translate(' + x + 'px,' + y + 'px)'
    clearTimeout(kept.fades)
    kept.fades = setTimeout(() => (kept.mark.style.opacity = '0'), 2500)
  }

  function find() {
    const el = kept.all[ask.element - 1]
    return el && el.isConnected && isDrawn(el) ? el : null
  }
  const GONE = 'The page has no element ' + ask.element + ' now. Read it again and take a number from there.'

  function aim() {
    const el = find()
    if (!el) return failed(GONE)
    if (el.disabled || el.getAttribute('aria-disabled') === 'true') return failed('This element is disabled.')
    if (ask.do === 'type' && isSecret(el)) return failed('Passwords, card numbers and codes are for the person to fill in by hand.')
    el.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' })
    const box = [...el.getClientRects()].find((r) => r.width > 0 && r.height > 0) || el.getBoundingClientRect()
    let [x, y] = [box.left + box.width / 2, box.top + box.height / 2]
    const top = el.getRootNode().elementFromPoint ? el.getRootNode().elementFromPoint(x, y) : null
    if (ask.do === 'click' && top && !el.contains(top) && !top.contains(el) && !(el.labels && [...el.labels].some((l) => l.contains(top)))) {
      return failed('Something else lies above it: ' + top.tagName.toLowerCase() + ' "' + short(top.innerText, 80) + '". Close that first.')
    }
    for (let view = el.ownerDocument.defaultView; view !== window && view.frameElement; view = view.parent) {
      const frame = view.frameElement.getBoundingClientRect()
      ;[x, y] = [x + frame.left, y + frame.top]
    }
    point(x, y)
    return answer({ state: 'done' })
  }

  function click(el) {
    const link = el.closest('a[href]')
    const target = link && link.getAttribute('target')
    // A new tab would open in another browser, where Claude cannot follow.
    if (target) link.removeAttribute('target')
    const box = el.getBoundingClientRect()
    const at = { bubbles: true, cancelable: true, composed: true, view: el.ownerDocument.defaultView, clientX: box.left + box.width / 2, clientY: box.top + box.height / 2, button: 0 }
    el.dispatchEvent(new PointerEvent('pointerdown', { ...at, pointerId: 1, pointerType: 'mouse', isPrimary: true, buttons: 1 }))
    el.dispatchEvent(new MouseEvent('mousedown', { ...at, buttons: 1, detail: 1 }))
    if (el.focus) el.focus({ preventScroll: true })
    el.dispatchEvent(new PointerEvent('pointerup', { ...at, pointerId: 1, pointerType: 'mouse', isPrimary: true }))
    el.dispatchEvent(new MouseEvent('mouseup', { ...at, detail: 1 }))
    el.click()
    if (target) setTimeout(() => link.setAttribute('target', target))
    return answer({ state: 'done' })
  }

  function type(el) {
    if (isSecret(el)) return failed('Passwords, card numbers and codes are for the person to fill in by hand.')
    const view = el.ownerDocument.defaultView
    if (el.tagName === 'SELECT') {
      const wanted = line(ask.text).toLowerCase()
      const option = [...el.options].find((o) => line(o.text).toLowerCase() === wanted || o.value.toLowerCase() === wanted)
      if (!option) return failed('There is no such option. There are: ' + [...el.options].map((o) => short(o.text, 40)).slice(0, 50).join(', '))
      el.value = option.value
    } else if (el.isContentEditable) {
      el.focus()
      el.ownerDocument.execCommand('selectAll')
      el.ownerDocument.execCommand('insertText', false, ask.text)
    } else if (el.tagName === 'TEXTAREA' || (el.tagName === 'INPUT' && !/^(checkbox|radio|file|submit|button|reset|image)$/.test(el.type))) {
      el.focus()
      // Some pages only hear of a change that goes past their own setter.
      const kind = el.tagName === 'INPUT' ? view.HTMLInputElement : view.HTMLTextAreaElement
      Object.getOwnPropertyDescriptor(kind.prototype, 'value').set.call(el, ask.text)
      if (ask.text && !el.value) return failed('The field does not take this. Its kind is "' + el.type + '".')
    } else {
      return failed('Nothing can be typed there. Click it instead.')
    }
    if (!el.isContentEditable) {
      el.dispatchEvent(new view.InputEvent('input', { bubbles: true, composed: true, data: ask.text, inputType: 'insertText' }))
      el.dispatchEvent(new view.Event('change', { bubbles: true }))
    }
    if (ask.enter) {
      const key = { key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true, cancelable: true, composed: true }
      const goes = el.dispatchEvent(new view.KeyboardEvent('keydown', key)) && el.dispatchEvent(new view.KeyboardEvent('keypress', key))
      el.dispatchEvent(new view.KeyboardEvent('keyup', key))
      if (goes && el.form && el.tagName === 'INPUT') el.form.requestSubmit()
    }
    return answer({ state: 'done' })
  }

  function scroll() {
    const by = (ask.text === 'up' ? -0.8 : 0.8) * innerHeight
    const page = document.scrollingElement || document.documentElement
    // Many pages stand still and move something inside.
    let box = document.elementFromPoint(innerWidth / 2, innerHeight / 2)
    while (box && box !== page && !(box.scrollHeight > box.clientHeight + 4 && /auto|scroll/.test(style(box).overflowY))) box = box.parentElement
    ;(box && box !== document.body ? box : page).scrollBy({ top: by, behavior: 'instant' })
    return answer({ state: 'done' })
  }

  try {
    if (ask.step === 'read') return read()
    if (ask.step === 'aim') return aim()
    if (ask.do === 'scroll') return scroll()
    const el = find()
    if (!el) return failed(GONE)
    return ask.do === 'type' ? type(el) : click(el)
  } catch (e) {
    return failed('The page says: ' + short(e, 200))
  }
})
