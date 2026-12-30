const round = (x) => `M${x} 38V28L${x + 1} 26V24L${x + 4} 18L${x + 7} 24V26L${x + 8} 28V38ZM${x} 40h8v4h-8Z`
const reload = [
  'M2 19A22 22 0 0 1 40 9L45 5L44 18L31 14L36 12A17 17 0 0 0 7 19Z' + round(9) + round(20) + round(31),
  'M5 28L12 13L15 12L17 8L24 3L25 12L23 16L24 19L17 34ZM4 30L16 36L14 40L2 34Z M21 32L28 17L31 16L33 12L40 7L41 16L39 20L40 23L33 38ZM20 34L32 40L30 44L18 38Z',
  'M41 28A17 17 0 1 1 34 10L29 15L44 17L43 2L38 7A22 22 0 1 0 46 28Z M18 31V22L20 19V16L24 10L28 16V19L30 22V31Z M18 33H30V37H18Z',
]
export const svg = (path) =>
  `<svg xmlns="http://www.w3.org/2000/svg" fill="currentColor" fill-rule="evenodd" viewBox="0 0 48 48"><path d="${path}"/></svg>`
export const icons = reload.map(svg)

// LED order matches sc-render/src/render/led.rs. Colour belongs to each protocol definition.
export const leds = ['#FFFFFF', '#00FFFF', '#FF0000', '#0000FF', '#FFF000', '#00FF00', '#FF7800', '#FF00FF']
export const defaultLeds = { noDig: 6, reload: 1, keepItems: 5, music: 7 }

export function protocols(icon) {
  return [
    {
      id: 'noDig',
      name: '禁止挖掘',
      path: 'M24 2a22 22 0 1 0 .01 0ZM10 13A18 18 0 0 0 35 38ZM13 10A18 18 0 0 1 38 35ZM12 32L20 24L23 27L15 35ZM24 20L28 16L21 12Q33 11 36 26L31 19L27 23Z',
    },
    { id: 'reload', name: '快速上膛', path: reload[icon] },
    {
      id: 'keepItems',
      name: '保留物品',
      path: 'M24 2L43 9V21Q42 37 24 46Q6 37 5 21V9ZM21 12H27V19H34V25H27V32H21V25H14V19H21Z',
    },
    {
      id: 'music',
      name: '区域音乐',
      path: 'M14 10L41 4V32A8 7 0 1 1 36 25.5V15L19 19V37A8 7 0 1 1 14 30.5Z',
    },
  ]
}
