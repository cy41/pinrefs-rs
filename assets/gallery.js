
const gallery = document.querySelector('.gallery');
const cards = Array.from(gallery.querySelectorAll('.card'));
const filters = Array.from(document.querySelectorAll('.filters button'));
const count = document.querySelector('.count');
const viewer = document.querySelector('#viewer');
const stage = viewer.querySelector('.viewer-stage');
const media = viewer.querySelector('.viewer-media');
const picture = viewer.querySelector('.viewer-image');
const video = viewer.querySelector('.viewer-video');
const title = viewer.querySelector('.viewer-title');
const details = viewer.querySelector('.viewer-details');
const size = viewer.querySelector('.size-button');
const close = viewer.querySelector('.viewer-close');
const previous = viewer.querySelector('.viewer-prev');
const next = viewer.querySelector('.viewer-next');
const countUnit = count.parentElement.dataset.countUnit;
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
    count.textContent = `${total} ${countUnit}${total === 1 ? '' : 's'}`;
  });
}

function updateSizeButton() {
  const available = !picture.hidden && picture.naturalWidth > 0 && (
    media.hasAttribute('data-actual-size') || picture.naturalWidth > picture.clientWidth ||
    picture.naturalHeight > picture.clientHeight
  );
  if (!available && document.activeElement === size) close.focus();
  size.hidden = !available;
  media.toggleAttribute('data-can-zoom', available);
}

function setActualSize(actual) {
  media.toggleAttribute('data-actual-size', actual);
  media.tabIndex = actual ? 0 : -1;
  size.textContent = actual ? 'Fit' : '100%';
  size.setAttribute('aria-label', actual ? 'Fit image to viewer' : 'Show image at actual size');
  if (!actual) media.scrollTo(0, 0);
}

function clearMedia() {
  if (media.contains(document.activeElement)) close.focus();
  setActualSize(false);
  picture.hidden = true;
  picture.removeAttribute('src');
  if (video.hasAttribute('src')) {
    video.pause();
    video.removeAttribute('src');
    video.load();
  }
  video.hidden = true;
  updateSizeButton();
}

function showItem() {
  clearMedia();
  const card = visible[index];
  const preview = card.querySelector('.image-button :is(img, video)');
  const badge = card.querySelector('.cover-label');
  const single = visible.length === 1;
  title.textContent = card.querySelector('.card-title').textContent;
  details.textContent = [
    card.querySelector('.dimensions').textContent,
    badge?.textContent,
    single ? '' : `${index + 1} / ${visible.length}`,
  ].filter(Boolean).join(' · ');
  if (preview instanceof HTMLVideoElement) {
    video.hidden = false;
    video.muted = true;
    video.src = preview.getAttribute('src').split('#')[0];
    video.play().catch(() => {});
  } else {
    picture.hidden = false;
    picture.alt = preview.alt;
    picture.src = preview.getAttribute('src');
  }
  previous.hidden = single;
  next.hidden = single;
  stage.classList.toggle('single', single);
}

function move(step) {
  if (visible.length < 2) return;
  index = (index + step + visible.length) % visible.length;
  showItem();
}

gallery.addEventListener('click', (event) => {
  const button = event.target.closest('.image-button');
  if (!button) return;
  opener = button;
  index = visible.indexOf(button.closest('.card'));
  showItem();
  viewer.showModal();
  if (!video.hidden) video.focus();
});
picture.addEventListener('load', updateSizeButton);
new ResizeObserver(updateSizeButton).observe(picture);
size.addEventListener('click', () => setActualSize(!media.hasAttribute('data-actual-size')));
picture.addEventListener('click', (event) => {
  if (size.hidden) return;
  if (media.hasAttribute('data-actual-size')) {
    setActualSize(false);
    size.focus();
    return;
  }
  const bounds = picture.getBoundingClientRect();
  const x = (event.clientX - bounds.left) / bounds.width;
  const y = (event.clientY - bounds.top) / bounds.height;
  setActualSize(true);
  media.scrollLeft = picture.offsetWidth * x - media.clientWidth / 2;
  media.scrollTop = picture.offsetHeight * y - media.clientHeight / 2;
  media.focus({ preventScroll: true });
});
previous.addEventListener('click', () => move(-1));
next.addEventListener('click', () => move(1));
close.addEventListener('click', () => viewer.close());
viewer.addEventListener('click', (event) => {
  if (event.target === viewer) viewer.close();
});
viewer.addEventListener('close', () => {
  if (viewer.open) return;
  clearMedia();
  opener?.focus({ preventScroll: true });
});
viewer.addEventListener('keydown', (event) => {
  if (event.defaultPrevented || media.contains(event.target) || event.altKey || event.ctrlKey ||
      event.metaKey || event.shiftKey) return;
  if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
    event.preventDefault();
    move(event.key === 'ArrowLeft' ? -1 : 1);
  }
});
