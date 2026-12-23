// Lists the books it may read with their word counts, and reads them again when the app says something changed.
import { connect } from './inkally-ext.js';

const $ = (id) => document.getElementById(id);
const fmt = new Intl.NumberFormat();

function show(books) {
  const list = $('books');
  list.replaceChildren(
    ...books.map((b) => {
      const li = document.createElement('li');
      const name = document.createElement('span');
      name.textContent = b.title; // text, never markup
      const n = document.createElement('span');
      n.className = 'n';
      n.textContent = fmt.format(b.wordCount);
      li.append(name, n);
      return li;
    }),
  );
  $('total').textContent = books.length ? `Total ${fmt.format(books.reduce((s, b) => s + b.wordCount, 0))} words` : '';
  $('status').textContent = books.length ? '' : 'No books to show. Check which books this extension may read in Extensions.';
}

try {
  const ink = await connect();
  let busy = false, again = false;
  async function load() {
    if (busy) { again = true; return; }
    busy = true;
    try {
      const { books } = await ink.call('books.list');
      show(books);
    } catch (e) {
      $('status').textContent = e.code === 'permission_denied' ? 'This extension has not been allowed to read your books.' : 'Could not load the books.';
    } finally {
      busy = false;
      if (again) { again = false; void load(); }
    }
  }
  ink.on('changes', () => void load());
  await load();
} catch {
  $('status').textContent = 'Could not reach InkAlly.';
}
