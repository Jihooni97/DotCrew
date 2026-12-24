'use strict';

function speak() {
  words();
  document.title = t('DotCrew 업데이트 기록', 'DotCrew updates');
}

document.addEventListener('click', e => {
  const b = e.target.closest('[data-lang]');
  if (b) { lang = b.dataset.lang; save('lang', lang); speak(); }
});

all('[data-tile]').forEach(c => tile(c, pixel));
// Every version has a figure of its own, from its name like the projects.
all('[data-figure]').forEach(c => drawFigure(c.getContext('2d'), figure(c.dataset.figure), 0, 0, 6));
speak();
