// Result rendering helpers: status badges, per-area numbers and warnings.

import {
  CONFIRM_HINT,
  FAILS_NEARLY_EVERYWHERE,
  ONE_COLOUR_NOTE,
  WORST_PIXEL_LABEL,
  WORST_PIXEL_NOTE,
  canConfirmColour,
  colourPlaces,
  failNote,
  failReason,
  failsNearlyEverywhere,
  formatRatio,
  foundGradient,
  gradientRange,
  hasNumbers,
  isMarkedOutlined,
  notMeasuredMessage,
  otherLineReason,
  passMessage,
  textShareReason,
  unconfirmedMessage,
} from './explain.js';
import { canSwapGradient, gradientPrompt, partOfGradientNote } from './gradient.js';
import { canMeasure, hasColourSuggestions } from './state.js';

const STATUS_ICON = {
  pass: '✓',
  fail: '✕',
  unverified: '?',
  unconfirmed: '?',
  none: '—',
};

const STATUS_TEXT = {
  pass: 'PASS',
  fail: 'FAIL',
  unverified: 'UNVERIFIED',
  unconfirmed: 'CAN’T CONFIRM',
  none: 'NOT RUN',
};

const KNOWN_STATUSES = new Set(['pass', 'fail', 'unverified', 'unconfirmed']);

function badgeStatus(status) {
  return KNOWN_STATUSES.has(status) ? status : 'none';
}

/** Build a status badge with an icon and text, so colour is never the only cue. */
export function createBadge(status) {
  const kind = badgeStatus(status);
  const badge = document.createElement('span');
  badge.className = `badge ${kind}`;

  const icon = document.createElement('span');
  icon.className = 'badge-icon';
  icon.setAttribute('aria-hidden', 'true');
  icon.textContent = STATUS_ICON[kind];

  const label = document.createElement('span');
  label.textContent = STATUS_TEXT[kind];

  badge.append(icon, label);
  return badge;
}

/** Warnings that belong to the area at a zero-based index. */
function areaWarnings(report, index) {
  if (!report || !Array.isArray(report.warnings)) {
    return [];
  }
  const prefix = `area ${index + 1}:`;
  return report.warnings.filter((warning) => warning.startsWith(prefix));
}

/**
 * True for a warning about the text-share limit alone. The row says the same in
 * plain words when it matters, so it is only among the measurement details.
 */
function isShareWarning(warning) {
  return /^area \d+: text share [\d.]+% exceeds the [\d.]+% limit$/.test(warning);
}

function setBadge(badge, status) {
  const kind = badgeStatus(status);
  if (badge.dataset.status === kind) {
    return;
  }
  badge.dataset.status = kind;
  badge.className = `badge ${kind}`;
  badge.replaceChildren();
  const icon = document.createElement('span');
  icon.className = 'badge-icon';
  icon.setAttribute('aria-hidden', 'true');
  icon.textContent = STATUS_ICON[kind];
  const label = document.createElement('span');
  label.textContent = STATUS_TEXT[kind];
  badge.append(icon, label);
}

/**
 * Write text only when it changed.
 *
 * The status element is a live region. Rewriting identical text on every
 * pointer move would make a screen reader announce the same result again and
 * again; this keeps announcements to the debounced result change.
 */
function setText(element, value) {
  if (element.textContent !== value) {
    element.textContent = value;
  }
}

function definition(label, value) {
  const term = document.createElement('dt');
  term.textContent = label;
  const description = document.createElement('dd');
  description.textContent = value;
  return [term, description];
}

function warningList(warnings) {
  const list = document.createElement('ul');
  list.className = 'area-warnings';
  for (const warning of warnings) {
    const item = document.createElement('li');
    item.textContent = warning;
    list.append(item);
  }
  return list;
}

/**
 * Render the overall status badge, summary and warnings.
 */
export function renderOverall(elements, { report, areaCount, stale }) {
  const { badge, summary, warnings, warningsHeading } = elements;
  if (report) {
    // The page's report says "unconfirmed" for a measured result the core
    // could not confirm and "unverified" for an area that was not measured.
    setBadge(badge, report.status);
    const counts = { pass: 0, fail: 0, unconfirmed: 0, unverified: 0 };
    for (const area of report.areas) {
      counts[area.status] = (counts[area.status] ?? 0) + 1;
    }
    const unmeasured = counts.unverified > 0 ? `, ${counts.unverified} unverified` : '';
    const text =
      `${report.areas.length} area${report.areas.length === 1 ? '' : 's'}: ` +
      `${counts.pass} pass, ${counts.fail} fail, ${counts.unconfirmed} can’t confirm${unmeasured}.`;
    const staleText = stale ? ' Showing the last valid result.' : '';
    if (summary.textContent !== text + staleText) {
      // Sighted users get the stale note under the list. Showing it here too
      // would wrap this line and move the field being edited.
      const note = document.createElement('span');
      note.className = 'visually-hidden';
      note.textContent = staleText;
      summary.replaceChildren(text, note);
    }
  } else {
    setBadge(badge, 'none');
    setText(
      summary,
      areaCount === 0 ? 'No areas yet.' : 'Waiting for a valid result.',
    );
  }

  if (warnings) {
    const next = (report?.warnings ?? []).filter((warning) => !isShareWarning(warning));
    if (warningsHeading) {
      warningsHeading.hidden = next.length === 0;
    }
    const signature = JSON.stringify(next);
    if (warnings.dataset.signature !== signature) {
      warnings.dataset.signature = signature;
      warnings.replaceChildren(
        ...next.map((warning) => {
          const item = document.createElement('li');
          item.textContent = warning;
          return item;
        }),
      );
    }
  }
}

/**
 * Build the text alternative for the heatmap: one table row per region.
 *
 * `existing` is the wrapper from the previous render, when there was one. The
 * wrapper is focusable, so it is reused and its table is replaced in place;
 * replacing the wrapper itself would move focus to the page body.
 */
function regionsTable(area, index, areaNumber, existing = null) {
  const captionText = `Failing regions in Area ${areaNumber ?? index + 1}`;
  const table = document.createElement('table');
  table.className = 'regions';

  const caption = document.createElement('caption');
  caption.textContent = captionText;
  table.append(caption);

  const head = document.createElement('thead');
  const headRow = document.createElement('tr');
  const columns = [
    { label: '#', name: 'Region' },
    { label: 'Position and size (image px)' },
    { label: 'Worst ratio' },
    { label: 'Severity' },
  ];
  for (const column of columns) {
    const cell = document.createElement('th');
    cell.scope = 'col';
    if (column.name) {
      // The visible symbol is short; the hidden word gives it an accessible name.
      const symbol = document.createElement('span');
      symbol.setAttribute('aria-hidden', 'true');
      symbol.textContent = column.label;
      const name = document.createElement('span');
      name.className = 'visually-hidden';
      name.textContent = column.name;
      cell.append(symbol, name);
    } else {
      cell.textContent = column.label;
    }
    headRow.append(cell);
  }
  head.append(headRow);

  const body = document.createElement('tbody');
  area.regions.forEach((region, regionIndex) => {
    const row = document.createElement('tr');
    const values = [
      String(regionIndex + 1),
      `x ${region.x}, y ${region.y}, ${region.width} wide, ${region.height} high`,
      formatRatio(region.worst_ratio),
      region.severity,
    ];
    for (const value of values) {
      const cell = document.createElement('td');
      cell.textContent = value;
      row.append(cell);
    }
    body.append(row);
  });
  table.append(head, body);

  // A narrow panel must not break words mid-word or push the page sideways.
  // Let this wrapper scroll horizontally instead; it is focusable so keyboard
  // users can reach the scrollbar, and its accessible name says what it holds.
  const scroll = existing ?? document.createElement('div');
  if (!existing) {
    scroll.className = 'regions-scroll';
    scroll.tabIndex = 0;
    scroll.setAttribute('role', 'region');
  }
  scroll.setAttribute('aria-label', captionText);
  scroll.replaceChildren(table);
  return scroll;
}

/**
 * Put `nodes` into `container` in order, keeping any node that is already a
 * child. A focused node that stays a child is not detached, so focus survives.
 */
function reconcileChildren(container, nodes) {
  const wanted = new Set(nodes);
  for (const child of Array.from(container.children)) {
    if (!wanted.has(child)) {
      child.remove();
    }
  }
  let reference = container.firstChild;
  for (const node of nodes) {
    if (node === reference) {
      reference = reference.nextSibling;
    } else {
      container.insertBefore(node, reference);
    }
  }
}

/** Reasons a measured result is never a pass or a fail. */
const CANNOT_CONFIRM = new Set([
  'outlined_fill_fails',
  'outlined_fill_passes',
  'too_close_to_call',
  'steep_gradient',
  'text_not_separated',
  'looks_outlined',
  'letters_may_be_hidden',
  'other_text_in_area',
  'gradient_not_matched',
  'gradient_reversed',
  'gradient_text_too_small',
]);

/** True when the area was measured but the result cannot be confirmed. */
function cannotConfirm(areaResult) {
  return CANNOT_CONFIRM.has(areaResult?.reason);
}

function colourChip(colour) {
  const chip = document.createElement('span');
  chip.className = 'text-colour-chip';
  chip.style.backgroundColor = colour;
  chip.setAttribute('aria-hidden', 'true');
  return chip;
}

function colourWithChip(colour) {
  const pair = document.createElement('span');
  pair.className = 'text-colour';
  pair.append(colourChip(colour), colour);
  return pair;
}

/** The two colours of a found gradient, each with its place, one per line. */
export function renderGradientColours(container, textColours) {
  const signature = JSON.stringify(textColours);
  if (container.dataset.signature === signature) {
    return;
  }
  container.dataset.signature = signature;
  const places = colourPlaces(textColours);
  const lines = [textColours.from, textColours.to].map((colour, i) => {
    const line = textNode('gradient-colour', ` about ${colour} ${places[i]}`);
    line.prepend(colourChip(colour));
    return line;
  });
  container.replaceChildren(...lines);
}

/** Say which colours were measured when the text is not one colour. */
function textColoursNote({ from, to, change }) {
  const note = document.createElement('p');
  note.className = 'area-text-colours';
  const places = colourPlaces({ change });
  if (places) {
    note.append(
      'The text colour changes from about ',
      colourWithChip(from),
      ` ${places[0]} to about `,
      colourWithChip(to),
      ` ${places[1]}.`,
    );
  } else {
    note.append(
      'The text is more than one colour, such as about ',
      colourWithChip(from),
      ' and about ',
      colourWithChip(to),
      '.',
    );
  }
  note.append(' Each part is compared with the background next to it.');
  return note;
}

/** The result to show for an area: "none" until it has been measured. */
function areaStatus(area, areaResult) {
  if (!canMeasure(area)) {
    return 'unverified';
  }
  // A measured result the core could not confirm reads as one: the same
  // words as an estimated colour that cannot be confirmed.
  if (cannotConfirm(areaResult) || areaResult?.status === 'unverified') {
    return 'unconfirmed';
  }
  return areaResult?.status ?? 'none';
}

/** Why a measured area failed, or null. */
function areaFailReason(report, area, areaResult) {
  return canMeasure(area) ? failReason(areaResult, report?.settings) : null;
}

/**
 * Fill in the always-visible row: the typical contrast, the status and, for a
 * fail or a typed colour over the text-share limit, the reason. A fail can have
 * a note under its reason. The typical contrast is the middle value, so it is
 * labelled "typical" and a FAIL beside a ratio above the threshold is explained.
 * The reason for a box with two lines is in the result, so here it only
 * describes the row's button for a screen reader. So does every reason of an area
 * that is not selected, whose row is one line. `onlyShareLimited` is true
 * when only the text-share limit stops text marked as outlined.
 */
export function renderAreaRow(row, { report, index, area, onlyShareLimited, selected }) {
  const areaResult = report?.areas?.[index];
  const measured = canMeasure(area) && hasNumbers(areaResult);
  setText(row.querySelector('.area-ratio-label'), measured ? 'typical' : '');
  setText(
    row.querySelector('.area-ratio'),
    measured ? formatRatio(areaResult.median_ratio) : '',
  );
  setBadge(row.querySelector('.badge'), areaStatus(area, areaResult));
  const shown =
    measured &&
    (areaFailReason(report, area, areaResult) ||
      textShareReason(areaResult, report?.settings, { onlyLimit: onlyShareLimited }));
  setRowText(row, '.area-reason', shown || (measured && otherLineReason(areaResult)), {
    visible: selected && Boolean(shown),
  });
  setRowText(row, '.area-fail-note', measured && failNote(areaResult), {
    visible: selected,
  });
}

/**
 * Set or hide a paragraph under an area's row. It describes the row's button
 * even while hidden, so it is emptied as well.
 */
function setRowText(row, selector, text, { visible = true } = {}) {
  const paragraph = row.closest('li')?.querySelector(`:scope > ${selector}`);
  if (paragraph) {
    setText(paragraph, text || '');
    paragraph.hidden = !text || !visible;
  }
}

function textNode(className, text) {
  const paragraph = document.createElement('p');
  paragraph.className = className;
  paragraph.textContent = text;
  return paragraph;
}

/**
 * A button inside a result, kept across renders so it keeps focus. Its name
 * says which area, since each open area can have one.
 */
function resultButton(container, action, label, number) {
  let button = container.querySelector(`:scope > .${action}`);
  if (!button) {
    button = document.createElement('button');
    button.type = 'button';
    button.className = action;
    button.dataset.action = action;
  }
  const area = document.createElement('span');
  area.className = 'visually-hidden';
  area.textContent = ` (Area ${number})`;
  button.replaceChildren(label, area);
  return button;
}

/** What each area result was last built from. */
const renderedResults = new WeakMap();

/**
 * True when `container` already shows these inputs; if not, remember them.
 * Moving an area renders on every frame, and the result rarely changes then.
 */
function isRendered(container, inputs) {
  if (renderedResults.get(container)?.every((value, i) => value === inputs[i])) {
    return true;
  }
  renderedResults.set(container, inputs);
  return false;
}

/**
 * Render what the result means, above the area's fields. The status itself is in
 * the row, so it is not repeated here. `confirm` is the place beside the colour
 * for "Confirm this colour".
 */
export function renderAreaResult(
  container,
  { report, index, area, areaNumber, confirm },
) {
  const number = areaNumber ?? index + 1;
  const areaResult = report?.areas?.[index];
  const inputs = [
    report,
    index,
    number,
    canMeasure(area),
    gradientPrompt(area, number),
    canSwapGradient(area, report?.areas?.[index]),
    hasColourSuggestions(area),
    area.colourEstimated,
    area.colourSuggested,
    area.oneColour,
    foundGradient(area, report?.areas?.[index]) !== null,
  ];
  if (isRendered(container, inputs)) {
    return;
  }
  const confirmNodes = confirmControls(confirm, areaResult, area, number);
  confirm.hidden = confirmNodes.length === 0;
  reconcileChildren(confirm, confirmNodes);
  if (area && !canMeasure(area)) {
    const message =
      gradientPrompt(area, number) ??
      (hasColourSuggestions(area)
        ? `Choose a possible text colour or set the text colour for Area ${number} to check it.`
        : `Set the text colour for Area ${number} to check it.`);
    reconcileChildren(container, [textNode('area-empty', message)]);
    return;
  }
  if (!areaResult) {
    reconcileChildren(container, [textNode('area-empty', 'No result yet.')]);
    return;
  }
  if (areaResult.reason === 'no_text_pixels') {
    const nodes = [];
    if (area.colourEstimated) {
      nodes.push(textNode('area-estimated', 'Colour estimated from the image.'));
    }
    nodes.push(
      textNode(
        'area-empty',
        areaResult.message ??
          'No pixels in this area match the text colour. Check the colour, or raise the text tolerance.',
      ),
    );
    reconcileChildren(container, nodes);
    return;
  }
  if (!hasNumbers(areaResult)) {
    // The text does not match its gradient or is too small for one. The report
    // has no numbers, so none are shown.
    const nodes = [textNode('area-unconfirmed', notMeasuredMessage(areaResult))];
    if (canSwapGradient(area, areaResult)) {
      nodes.push(
        resultButton(container, 'swap-gradient', 'Swap the two colours', number),
      );
    }
    reconcileChildren(container, nodes);
    return;
  }

  const gradient = foundGradient(area, areaResult) !== null;
  const nodes = [];
  if (cannotConfirm(areaResult)) {
    nodes.push(
      textNode(
        'area-unconfirmed',
        unconfirmedMessage(areaResult, {
          gradient,
          unconfirmedColour: area.colourEstimated === true || area.colourSuggested === true,
          settings: report.settings,
        }),
      ),
    );
  }
  const passed = passMessage(areaResult);
  if (passed) {
    nodes.push(textNode('area-passed', passed));
  }
  reconcileChildren(container, nodes);
}

/** The button to confirm an estimated colour, with its hint, or nothing. */
function confirmControls(container, areaResult, area, number) {
  // Two colours are shown for a gradient, so there is no one to confirm.
  if (
    !canMeasure(area) ||
    !hasNumbers(areaResult) ||
    !cannotConfirm(areaResult) ||
    !canConfirmColour(area, areaResult) ||
    foundGradient(area, areaResult) !== null
  ) {
    return [];
  }
  const button = resultButton(
    container,
    'confirm-colour',
    'Confirm this colour',
    number,
  );
  // The message of an unmarked area says what confirming does.
  if (!isMarkedOutlined(areaResult)) {
    button.removeAttribute('aria-describedby');
    return [button];
  }
  const hint = textNode('area-confirm-hint', CONFIRM_HINT);
  hint.id = `area-${area.id}-confirm-hint`;
  button.setAttribute('aria-describedby', hint.id);
  return [hint, button];
}

/**
 * Render one area's numbers, their notes and warnings, and the closed
 * "Measurement details" section. Empty when nothing was measured.
 */
export function renderAreaFigures(container, { report, index, area, areaNumber }) {
  const areaResult = report?.areas?.[index];
  const measured = canMeasure(area) && hasNumbers(areaResult);
  const inputs = [
    report,
    index,
    areaNumber,
    measured,
    area.colourEstimated,
    area.oneColour,
    foundGradient(area, areaResult) !== null,
  ];
  if (isRendered(container, inputs)) {
    return;
  }
  if (!measured) {
    reconcileChildren(container, []);
    return;
  }

  const stats = document.createElement('dl');
  stats.className = 'area-stats';
  for (const [label, value] of [
    ['Typical contrast (middle value)', formatRatio(areaResult.median_ratio)],
    [WORST_PIXEL_LABEL, formatRatio(areaResult.worst_ratio)],
    ['Failing', `${areaResult.failing_pct.toFixed(2)}%`],
  ]) {
    const group = document.createElement('div');
    group.append(...definition(label, value));
    stats.append(group);
  }
  // The colours of a found gradient are shown in place of the colour field.
  const gradient = foundGradient(area, areaResult) !== null;
  const nodes = [stats, textNode('area-pixel-note', WORST_PIXEL_NOTE)];
  const range = gradientRange(areaResult, report.settings);
  if (range) {
    nodes.push(textNode('area-gradient-range', range));
  }
  const seenPart = partOfGradientNote(areaResult);
  if (seenPart) {
    nodes.push(textNode('area-gradient-part', seenPart));
  }
  if (area.oneColour && colourPlaces(areaResult.text_colours)) {
    nodes.push(textNode('area-one-colour', ONE_COLOUR_NOTE));
  }
  if (areaResult.text_colours && !gradient) {
    nodes.push(textColoursNote(areaResult.text_colours));
  }

  const areaOwn = areaWarnings(report, index);
  const shareWarnings = areaOwn.filter(isShareWarning);
  const warnings = areaOwn.filter((warning) => !isShareWarning(warning));
  if (warnings.length > 0) {
    nodes.push(warningList(warnings));
  }

  // The section, its summary and the regions wrapper can hold focus, so they
  // are kept across renders and only their contents change.
  let details = container.querySelector(':scope > .area-measurements');
  if (!details) {
    details = document.createElement('details');
    details.className = 'area-measurements';
    details.dataset.group = 'measurements';
    const summary = document.createElement('summary');
    summary.textContent = 'Measurement details';
    details.append(summary);
  }
  const content = [details.querySelector(':scope > summary')];
  const reason = areaFailReason(report, area, areaResult);
  if (reason) {
    content.push(textNode('area-fail-reason', reason));
  }
  const otherLine = otherLineReason(areaResult);
  if (otherLine) {
    content.push(textNode('area-other-line', otherLine));
  }
  if (area.colourEstimated) {
    content.push(textNode('area-estimated', 'Colour estimated from the image.'));
  }
  const extra = document.createElement('dl');
  extra.append(
    ...definition('Text share', `${(areaResult.text_share * 100).toFixed(2)}%`),
    ...definition('Reliability', areaResult.reliability),
  );
  content.push(extra);
  if (shareWarnings.length > 0) {
    content.push(warningList(shareWarnings));
  }
  const oldTable = details.querySelector(':scope > .regions-scroll');
  if (failsNearlyEverywhere(areaResult, report)) {
    content.push(textNode('regions-everywhere', FAILS_NEARLY_EVERYWHERE));
  } else if (areaResult.regions.length > 0) {
    content.push(
      regionsTable(areaResult, index, areaNumber, oldTable),
    );
    if (areaResult.regions_omitted > 0) {
      content.push(
        textNode(
          'regions-omitted',
          `${areaResult.regions_omitted} more failing region` +
            `${areaResult.regions_omitted === 1 ? '' : 's'} not listed.`,
        ),
      );
    }
  }
  if (oldTable === document.activeElement && !content.includes(oldTable)) {
    // The focused table is about to go, so its section keeps the focus.
    content[0].focus();
  }
  reconcileChildren(details, content);
  nodes.push(details);
  reconcileChildren(container, nodes);
}

const renderedReports = new WeakMap();

/** Put the full report JSON into the collapsed details block. */
export function renderReportJson(element, report) {
  if (renderedReports.get(element) === report) {
    return;
  }
  renderedReports.set(element, report);
  element.textContent = report ? JSON.stringify(report, null, 2) : '';
}