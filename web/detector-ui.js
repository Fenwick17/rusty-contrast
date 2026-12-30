// The text detection model: its status in the footer, the download dialog, the
// progress, and removal from the footer or the More menu.
//
// The status element is a polite live region. It is rewritten on state changes
// and at 0, 25, 50, 75 and 100 percent, so a progress tick does not announce on
// every chunk. The <progress> element and its value text update on every tick.

import {
  detectorSupport,
  downloadModel,
  loadManifest,
  modelStatus,
  removeModel,
} from './detector.js';
import {
  formatDownloadSize,
  formatMegabytes,
  manifestTotalBytes,
  mapDownloadError,
  progressMilestone,
} from './detector-helpers.js';

const ANNOUNCE_DEBOUNCE_MS = 400;

/** The icon beside the status. "checking" has none: nothing is known yet. */
const STATE_ICONS = {
  ready: 'ready',
  'not-downloaded': 'download',
  downloading: 'download',
  error: 'warning',
  unsupported: 'warning',
};

export function initDetectorUi({ onDownloaded, moreMenu } = {}) {
  const status = document.getElementById('detector-status');
  const icons = document.querySelectorAll('.model-icon');
  const size = document.getElementById('detector-size');
  const downloadButton = document.getElementById('detector-download');
  const removeButton = document.getElementById('detector-remove');
  const menuRemoveButton = document.getElementById('menu-remove-model');
  const errorCopy = document.getElementById('detector-error');
  const progressWrap = document.getElementById('detector-progress-wrap');
  const progress = document.getElementById('detector-progress');
  const progressText = document.getElementById('detector-progress-text');
  const cancelButton = document.getElementById('detector-cancel');
  const toolbarDownload = document.getElementById('find-text-model-download');
  const findButton = document.getElementById('find-text');
  const toolbar = document.getElementById('toolbar');
  const fileInput = document.getElementById('file');
  const chooseImageButton = document.getElementById('choose-image');
  const dialog = document.getElementById('detector-confirm');
  const dialogHeading = document.getElementById('detector-confirm-heading');
  const dialogText = document.getElementById('detector-confirm-text');
  const dialogDownload = document.getElementById('detector-confirm-download');
  const dialogCancel = document.getElementById('detector-confirm-cancel');

  let manifest = null;
  let state = { kind: 'checking' };
  let controller = null;
  let announceTimer = null;
  let pendingAnnouncement = null;
  let lastMilestone = -1;
  let dialogInvoker = downloadButton;
  let pendingAutoDetect = false;

  function setStatus(text) {
    if (status.textContent !== text) {
      status.textContent = text;
    }
  }

  function announce(text, { immediate = false } = {}) {
    pendingAnnouncement = text;
    if (announceTimer !== null) {
      clearTimeout(announceTimer);
      announceTimer = null;
    }
    if (immediate) {
      const value = pendingAnnouncement;
      pendingAnnouncement = null;
      setStatus(value);
      return;
    }
    announceTimer = setTimeout(() => {
      announceTimer = null;
      const value = pendingAnnouncement;
      pendingAnnouncement = null;
      if (value) {
        setStatus(value);
      }
    }, ANNOUNCE_DEBOUNCE_MS);
  }

  function statusText() {
    switch (state.kind) {
      case 'checking':
        return 'Checking the text detection model…';
      case 'unsupported':
        return `Text detection is not available: ${state.reason}`;
      case 'not-downloaded':
        return (
          'Text detection model not downloaded.' +
          (state.note ? ` ${state.note}` : '') +
          (state.sessionOnly
            ? ' This browser cannot store it, so it will only be kept for this session.'
            : '')
        );
      case 'downloading':
        return (
          'Downloading the text detection model: ' +
          `${formatMegabytes(state.received)} of ${formatMegabytes(state.total)} MB.`
        );
      case 'ready':
        return (
          `Text detection model ready (${formatMegabytes(state.bytes)} MB stored).` +
          (state.sessionOnly
            ? ' It will only be kept for this session.'
            : '')
        );
      case 'error':
        return `Could not download the text detection model: ${state.message}`;
      default:
        return '';
    }
  }

  function renderProgress() {
    const total = state.total || 0;
    const received = state.received || 0;
    const percent = state.percent || 0;
    progress.value = percent;
    progressText.textContent =
      `${formatMegabytes(received)} of ${formatMegabytes(total)} MB (${percent}%)`;
    const milestone = progressMilestone(percent);
    if (milestone !== lastMilestone) {
      lastMilestone = milestone;
      announce(statusText());
    }
  }

  /**
   * Move focus to the control that opened the dialog, or to the next best one.
   * A control can be hidden or disabled.
   */
  function restoreFocus() {
    const target = [
      dialogInvoker,
      cancelButton,
      removeButton,
      downloadButton,
      findButton,
      fileInput,
      chooseImageButton,
    ].find((element) => !element.disabled && element.checkVisibility());
    target?.focus();
  }

  function render() {
    const downloading = state.kind === 'downloading';
    // Beside the status, not in it, so it is not announced on each change.
    if (manifest) {
      size.textContent = ` (${formatMegabytes(manifestTotalBytes(manifest))} MB)`;
    }
    // Either control can stop taking focus below: the download button goes
    // once the model is ready, and Cancel is hidden with the progress.
    const hadFocus =
      document.activeElement === downloadButton ||
      progressWrap.contains(document.activeElement);
    downloadButton.disabled =
      state.kind === 'checking' ||
      state.kind === 'unsupported' ||
      state.kind === 'ready' ||
      !manifest;
    // Keep the invoking button focusable while a download runs so focus can
    // return to it when the dialog closes, but do not let it start a second
    // download.
    downloadButton.setAttribute('aria-disabled', String(downloading));
    toolbarDownload.setAttribute('aria-disabled', String(downloading));
    for (const icon of icons) {
      icon.toggleAttribute('hidden', icon.dataset.icon !== STATE_ICONS[state.kind]);
    }
    const ready = state.kind === 'ready';
    removeButton.disabled = !ready;
    menuRemoveButton.disabled = !ready;
    removeButton.hidden = !ready;
    downloadButton.hidden = ready;
    errorCopy.hidden = state.kind !== 'error';
    errorCopy.textContent = state.kind === 'error' ? statusText() : '';
    progressWrap.hidden = !downloading;
    toolbar.classList.toggle('downloading', downloading);
    // The progress row shows the same text. The live region stays, unseen, so
    // the milestones are still announced.
    status.classList.toggle('visually-hidden', downloading);
    if (hadFocus && (downloadButton.disabled || !downloading)) {
      restoreFocus();
    }
    if (downloading) {
      renderProgress();
    }
    announce(statusText(), { immediate: true });
  }

  async function refresh() {
    state = { kind: 'checking' };
    render();
    const support = detectorSupport();
    if (!support.supported) {
      state = { kind: 'unsupported', reason: support.reason };
      render();
      return;
    }
    let stored;
    try {
      stored = await modelStatus();
    } catch (error) {
      state = { kind: 'error', message: mapDownloadError(error) };
      render();
      return;
    }
    if (stored.state === 'ready') {
      manifest = stored.manifest;
      state = {
        kind: 'ready',
        bytes: stored.bytes,
        sessionOnly: stored.sessionOnly,
      };
      render();
      return;
    }
    try {
      manifest = await loadManifest();
    } catch (error) {
      state = { kind: 'error', message: mapDownloadError(error) };
      render();
      return;
    }
    state = { kind: 'not-downloaded', sessionOnly: support.sessionOnly, note: '' };
    render();
  }

  async function startDownload(autoDetect = false) {
    if (!manifest) {
      return;
    }
    controller = new AbortController();
    lastMilestone = -1;
    state = {
      kind: 'downloading',
      received: 0,
      total: manifestTotalBytes(manifest),
      percent: 0,
    };
    render();
    try {
      const result = await downloadModel({
        signal: controller.signal,
        onProgress: (progressUpdate) => {
          if (state.kind !== 'downloading') {
            return;
          }
          state = {
            ...state,
            received: progressUpdate.received,
            total: progressUpdate.total,
            percent: progressUpdate.percent,
          };
          renderProgress();
        },
      });
      state = {
        kind: 'ready',
        bytes: result.bytes,
        sessionOnly: result.sessionOnly,
      };
      render();
      onDownloaded?.({ autoDetect, ...result });
    } catch (error) {
      if (error?.kind === 'aborted' || error?.name === 'AbortError') {
        state = {
          kind: 'not-downloaded',
          sessionOnly: detectorSupport().sessionOnly,
          note: 'Download cancelled; nothing was stored.',
        };
        render();
        restoreFocus();
        return;
      }
      state = { kind: 'error', message: mapDownloadError(error) };
      render();
    } finally {
      controller = null;
    }
  }

  async function openDownloadDialog(invoker = downloadButton, { autoDetect = false } = {}) {
    if (state.kind === 'downloading') {
      return;
    }
    if (!manifest) {
      try {
        manifest = await loadManifest();
      } catch (error) {
        state = { kind: 'error', message: mapDownloadError(error) };
        render();
        return;
      }
    }
    dialogInvoker = invoker;
    pendingAutoDetect = autoDetect;
    dialogText.textContent =
      'Finding text needs this model. ' +
      'This is a one-time download from this site. The model runs on your ' +
      'device; your images never leave it. It uses memory and CPU while it ' +
      'runs. It is stored in your browser and can be removed at any time. ' +
      `The download is ${formatDownloadSize(manifestTotalBytes(manifest))}.`;
    dialog.showModal();
    dialogHeading.focus();
  }

  downloadButton.addEventListener('click', () => {
    openDownloadDialog(downloadButton);
  });

  dialogDownload.addEventListener('click', () => {
    const autoDetect = pendingAutoDetect;
    dialog.close();
    startDownload(autoDetect);
  });

  dialogCancel.addEventListener('click', () => {
    dialog.close();
  });

  dialog.addEventListener('close', () => {
    pendingAutoDetect = false;
    // The browser has already returned focus to the control that opened the
    // dialog, if it can take it. This event comes later, so only step in when
    // focus was lost: the user may have moved on to another control.
    const active = document.activeElement;
    if (!active || active === document.body || dialog.contains(active)) {
      restoreFocus();
    }
  });

  cancelButton.addEventListener('click', () => {
    controller?.abort();
  });

  async function remove() {
    removeButton.disabled = true;
    menuRemoveButton.disabled = true;
    try {
      const stored = await removeModel();
      state = {
        kind: 'not-downloaded',
        sessionOnly: stored.sessionOnly,
        note: 'The downloaded model was removed.',
      };
    } catch (error) {
      state = { kind: 'error', message: mapDownloadError(error) };
    }
    render();
  }

  removeButton.addEventListener('click', async () => {
    await remove();
    // The button has gone. Leave the focus alone if the user has moved it.
    if ([null, document.body, removeButton].includes(document.activeElement)) {
      downloadButton.focus();
    }
  });

  menuRemoveButton.addEventListener('click', () => {
    moreMenu?.close({ returnFocus: true });
    remove();
  });

  refresh();

  return { openDownloadDialog, refresh };
}
