// The "More" button and the panel it opens: a disclosure, not an ARIA menu,
// because the panel also holds a file input and help text.

/** Wire up the button. Returns ways to close the panel after an action. */
export function initMoreMenu() {
  const wrapper = document.getElementById('more-actions');
  const button = document.getElementById('more-button');
  const panel = document.getElementById('more-menu');

  function setOpen(open) {
    panel.hidden = !open;
    button.setAttribute('aria-expanded', String(open));
  }

  function focusButton() {
    button.focus();
  }

  /** The focus moves before the panel goes, so it is never lost. */
  function close({ returnFocus = false } = {}) {
    if (panel.hidden) {
      return;
    }
    if (returnFocus) {
      focusButton();
    }
    setOpen(false);
  }

  button.addEventListener('click', () => setOpen(panel.hidden));

  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && !panel.hidden) {
      event.preventDefault();
      close({ returnFocus: true });
    }
  });

  document.addEventListener('pointerdown', (event) => {
    if (!wrapper.contains(event.target)) {
      close();
    }
  });

  // Tabbing out closes it. The system file picker also takes the focus, but
  // then there is no next element, and the panel stays.
  wrapper.addEventListener('focusout', (event) => {
    if (event.relatedTarget && !wrapper.contains(event.relatedTarget)) {
      close();
    }
  });

  return { close, focusButton };
}
