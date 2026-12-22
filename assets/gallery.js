
const gallery = document.querySelector('.gallery');
const cards = Array.from(gallery.querySelectorAll('.card'));
const filters = Array.from(document.querySelectorAll('.filters button'));
const count = document.querySelector('.count');
const viewer = document.querySelector('#viewer');
const stage = viewer.querySelector('.viewer-stage');
const picture = viewer.querySelector('.viewer-image');
const title = viewer.querySelector('.viewer-title');
const details = viewer.querySelector('.viewer-details');
const previous = viewer.querySelector('.viewer-prev');
const next = viewer.querySelector('.viewer-next');
let visible = cards;
let index = 0;
let opener;

for (const button of filters) {
  button.addEventListener('click', () => {
    const shape = button.dataset.shape;
    for (const filter of filters) filter.setAttribute('aria-pressed', String(filter === button));
    for (const card of cards) card.hidden = shape !== 'all' && card.dataset.shape !== shape;
    visible = cards.filter((card) => !card.hidden);
    const total = visible.length;
    count.textContent = `${total} ${total === 1 ? 'image' : 'images'}`;
  });
}

function showPicture() {
  const card = visible[index];
  const image = card.querySelector('img');
  const cover = card.querySelector('.cover-label');
  const single = visible.length === 1;
  title.textContent = card.querySelector('.card-title').textContent;
  details.textContent = [
    card.querySelector('.dimensions').textContent,
    cover?.textContent,
    single ? '' : `${index + 1} / ${visible.length}`,
  ].filter(Boolean).join(' · ');
  picture.alt = image.alt;
  picture.src = image.getAttribute('src');
  previous.hidden = single;
  next.hidden = single;
  stage.classList.toggle('single', single);
}

function move(step) {
  if (visible.length < 2) return;
  index = (index + step + visible.length) % visible.length;
  showPicture();
}

gallery.addEventListener('click', (event) => {
  const button = event.target.closest('.image-button');
  if (!button) return;
  opener = button;
  index = visible.indexOf(button.closest('.card'));
  showPicture();
  viewer.showModal();
});
previous.addEventListener('click', () => move(-1));
next.addEventListener('click', () => move(1));
viewer.querySelector('.viewer-close').addEventListener('click', () => viewer.close());
viewer.addEventListener('click', (event) => {
  if (event.target === viewer) viewer.close();
});
viewer.addEventListener('close', () => {
  picture.removeAttribute('src');
  opener?.focus({ preventScroll: true });
});
viewer.addEventListener('keydown', (event) => {
  if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
    event.preventDefault();
    move(event.key === 'ArrowLeft' ? -1 : 1);
  }
});
