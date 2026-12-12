// Result rendering helpers: status badges, per-area numbers and warnings.

import { hasColourSuggestions, hasTextColour } from './state.js';

const STATUS_ICON = {
  pass: '✓',
  fail: '✕',
  unverified: '?',
  none: '—',
};

const STATUS_TEXT = {
  pass: 'PASS',
  fail: 'FAIL',
  unverified: 'UNVERIFIED',
  none: 'NOT RUN',
};

const KNOWN_STATUSES = new Set(['pass', 'fail', 'unverified']);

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
export function areaWarnings(report, index) {
  if (!report || !Array.isArray(report.warnings)) {
    return [];
  }
  const prefix = `area ${index + 1}:`;
  return report.warnings.filter((warning) => warning.startsWith(prefix));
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
    setBadge(badge, report.status);
    const counts = { pass: 0, fail: 0, unverified: 0 };
    for (const area of report.areas) {
      counts[area.status] = (counts[area.status] ?? 0) + 1;
    }
    setText(
      summary,
      `${report.areas.length} area${report.areas.length === 1 ? '' : 's'}: ` +
        `${counts.pass} pass, ${counts.fail} fail, ${counts.unverified} unverified.` +
        (stale ? ' Showing the last valid result.' : ''),
    );
  } else {
    setBadge(badge, 'none');
    setText(
      summary,
      areaCount === 0 ? 'No areas yet.' : 'Waiting for a valid result.',
    );
  }

  if (warnings) {
    const next = report?.warnings ?? [];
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
      `${region.worst_ratio.toFixed(2)}:1`,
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

/** Render one area's status badge, numbers, regions, reliability and warnings. */
export function renderAreaResult(container, { report, index, area, areaNumber }) {
  // Keep the focusable regions wrapper across renders. It is the only
  // focusable element in this panel, so reusing it keeps focus where it was.
  const existingScroll = container.querySelector(':scope > .regions-scroll');
  const nodes = [];
  if (area && !hasTextColour(area)) {
    const header = document.createElement('p');
    header.className = 'area-result-header';
    header.append(createBadge('unverified'));
    const message = document.createElement('p');
    message.className = 'area-empty';
    const number = areaNumber ?? index + 1;
    message.textContent = hasColourSuggestions(area)
      ? `Choose a possible text colour or set the text colour for Area ${number} to check it.`
      : `Set the text colour for Area ${number} to check it.`;
    nodes.push(header, message);
    reconcileChildren(container, nodes);
    return;
  }
  const areaResult = report?.areas?.[index];
  if (!areaResult) {
    const empty = document.createElement('p');
    empty.className = 'area-empty';
    empty.textContent = 'No result yet.';
    nodes.push(createBadge('none'), empty);
    reconcileChildren(container, nodes);
    return;
  }

  const header = document.createElement('p');
  header.className = 'area-result-header';
  header.append(createBadge(areaResult.status));
  nodes.push(header);

  if (areaResult.reason === 'no_text_pixels') {
    if (area.colourEstimated) {
      const estimated = document.createElement('p');
      estimated.className = 'area-estimated';
      estimated.textContent = 'Colour estimated from the image.';
      nodes.push(estimated);
    }
    const message = document.createElement('p');
    message.className = 'area-empty';
    message.textContent =
      areaResult.message ??
      'No pixels in this area match the text colour. Check the colour, or raise the text tolerance.';
    nodes.push(message);
    reconcileChildren(container, nodes);
    return;
  }

  const list = document.createElement('dl');
  list.className = 'area-stats';
  list.append(
    ...definition('Median ratio', `${areaResult.median_ratio.toFixed(2)}:1`),
    ...definition('Worst ratio', `${areaResult.worst_ratio.toFixed(2)}:1`),
    ...definition('Failing', `${areaResult.failing_pct.toFixed(2)}%`),
    ...definition('Text share', `${(areaResult.text_share * 100).toFixed(2)}%`),
    ...definition('Reliability', areaResult.reliability),
  );

  if (area.colourEstimated) {
    const estimated = document.createElement('p');
    estimated.className = 'area-estimated';
    estimated.textContent = 'Colour estimated from the image.';
    nodes.push(estimated);
  }
  nodes.push(list);

  if (areaResult.regions.length > 0) {
    nodes.push(regionsTable(areaResult, index, areaNumber, existingScroll));
    if (areaResult.regions_omitted > 0) {
      const omitted = document.createElement('p');
      omitted.className = 'regions-omitted';
      omitted.textContent =
        `${areaResult.regions_omitted} more failing region` +
        `${areaResult.regions_omitted === 1 ? '' : 's'} not listed ` +
        `(raise Max regions in Advanced settings to see them).`;
      nodes.push(omitted);
    }
  }

  const warnings = areaWarnings(report, index);
  if (warnings.length > 0) {
    nodes.push(warningList(warnings));
  }
  reconcileChildren(container, nodes);
}

/** Put the full report JSON into the collapsed details block. */
export function renderReportJson(element, report) {
  element.textContent = report ? JSON.stringify(report, null, 2) : '';
}