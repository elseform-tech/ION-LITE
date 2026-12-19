async function renderDiagram(event) {
  if (event.source !== parent || parent === window || event.ports.length !== 1) return
  window.removeEventListener('message', renderDiagram)
  const port = event.ports[0]
  const {source, dark} = event.data ?? {}
  const target = document.querySelector('main')
  async function draw(dark) {
    document.documentElement.style.colorScheme = dark ? 'dark' : 'light'
    const axis = { labelFontSize: 12, titleFontSize: 13, showTick: false, axisLineWidth: 1 }
    mermaid.initialize({
      startOnLoad: false, securityLevel: 'strict', suppressErrorRendering: true,
      maxTextSize: 20000, maxEdges: 300, htmlLabels: false,
      theme: 'base',
      themeVariables: {
        fontFamily: 'system-ui, sans-serif', fontSize: '14px',
        ...(dark ? {
          darkMode: true, background: '#191a1e', textColor: '#eceef3',
          primaryColor: '#283655', primaryBorderColor: '#93b4ff', primaryTextColor: '#eceef3',
          secondaryColor: '#20413f', tertiaryColor: '#23252b', lineColor: '#adbcda',
          edgeLabelBackground: '#191a1e', clusterBkg: '#23252b', clusterBorder: '#536381',
          xyChart: {
            backgroundColor: '#191a1e', plotColorPalette: '#93b4ff,#61d3c4,#ffb378,#c3a6ff,#ff92b5',
            titleColor: '#eceef3', xAxisTitleColor: '#eceef3', yAxisTitleColor: '#eceef3',
            xAxisLineColor: '#8393af', yAxisLineColor: '#8393af',
            xAxisLabelColor: '#c2c9d9', yAxisLabelColor: '#c2c9d9',
          },
        } : {
          primaryColor: '#eef3ff', primaryBorderColor: '#5271ce', primaryTextColor: '#182b59',
          secondaryColor: '#eaf7f5', tertiaryColor: '#f6f8fc', lineColor: '#50648d',
          edgeLabelBackground: '#ffffff', clusterBkg: '#f6f8fc', clusterBorder: '#bdcbe5',
          xyChart: {
            backgroundColor: '#ffffff', plotColorPalette: '#365ed5,#007b76,#a04b16,#7651b5,#ae365a',
            xAxisLineColor: '#9eacc2', yAxisLineColor: '#9eacc2',
            xAxisLabelColor: '#3e4d67', yAxisLabelColor: '#3e4d67',
          },
        }),
      },
      flowchart: { nodeSpacing: 30, rankSpacing: 50, padding: 14 },
      xyChart: { width: 620, height: 232, titleFontSize: 16, xAxis: axis, yAxis: axis },
    })
    const { svg } = await mermaid.render('ionDiagram', source)
    const template = document.createElement('template')
    template.innerHTML = svg
    const drawing = template.content.querySelector('svg')
    drawing.querySelectorAll('script, image, iframe, object, embed, animate, set').forEach(node => node.remove())
    drawing.querySelectorAll('a').forEach(link => link.replaceWith(...link.childNodes))
    target.replaceChildren(drawing)
  }
  try {
    // Keep per-diagram configuration and interactive directives out of static previews.
    if (typeof source !== 'string' || source.length > 20000 || /^\s*---|%%\{|^\s*click\s/im.test(source)) throw new Error('Unsupported diagram')
    await draw(dark === true)
    let pending = Promise.resolve()
    port.onmessage = ({ data }) => {
      if (typeof data === 'boolean') pending = pending.then(() => draw(data)).catch(() => {})
    }
    port.postMessage(target.getBoundingClientRect().height + 2)
  } catch {
    port.postMessage(0)
    port.close()
  }
}
window.addEventListener('message', renderDiagram)
