import test from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import {
  AREAS_SCHEMA_VERSION,
  areasFileName,
  buildAreasFile,
  hasUnusedSettings,
  parseAreasFile,
} from '../../areas-file.js';

// A hand-written stand-in for the core parser. The real parser is
// `Rgb8::from_hex`, tested in Rust and used through WASM by the page. This
// stand-in follows the same documented rules: 3 or 6 hex digits, an optional
// leading #, three digits expand by doubling, and anything else throws.
function parseColour(value) {
  if (typeof value !== 'string') {
    throw new Error('not a string');
  }
  const hex = value.replace(/^#/, '');
  if (/^[0-9a-f]{3}$/i.test(hex)) {
    const [r, g, b] = hex.toLowerCase();
    return `#${r}${r}${g}${g}${b}${b}`;
  }
  if (/^[0-9a-f]{6}$/i.test(hex)) {
    return `#${hex.toLowerCase()}`;
  }
  throw new Error('invalid hex');
}

function parse(text, imageWidth = 400, imageHeight = 200) {
  return parseAreasFile(text, { imageWidth, imageHeight, parseColour });
}

function file(overrides = {}) {
  return JSON.stringify({
    schema_version: 1,
    image: { name: 'photo.png', width: 400, height: 200 },
    areas: [{ x: 0, y: 0, width: 10, height: 10, colour: '#ffffff' }],
    settings: { threshold: 4.5 },
    ...overrides,
  });
}

test('areasFileName keeps the image name and appends .areas.json', () => {
  assert.equal(areasFileName('photo.png'), 'photo.png.areas.json');
  assert.equal(areasFileName('  photo.jpg  '), 'photo.jpg.areas.json');
  assert.equal(areasFileName(''), 'image.areas.json');
  assert.equal(areasFileName(null), 'image.areas.json');
});

test('buildAreasFile writes the versioned shape with integer pixels', () => {
  const built = buildAreasFile({
    imageName: 'photo.png',
    imageWidth: 400,
    imageHeight: 200,
    areas: [
      { id: 7, x: 1.4, y: 2.6, width: 10.2, height: 20.8, colour: '#ffffff' },
    ],
    settings: { threshold: 4.5, text_tolerance: 12, max_text_share: undefined },
  });
  assert.deepEqual(built, {
    schema_version: AREAS_SCHEMA_VERSION,
    image: { name: 'photo.png', width: 400, height: 200 },
    areas: [{ x: 1, y: 3, width: 10, height: 21, colour: '#ffffff' }],
    settings: { threshold: 4.5, text_tolerance: 12 },
  });
});

test('buildAreasFile writes a not-set colour as null', () => {
  const built = buildAreasFile({
    imageName: 'photo.png',
    imageWidth: 400,
    imageHeight: 200,
    areas: [{ x: 1, y: 2, width: 10, height: 20, colour: null }],
    settings: {},
  });
  assert.deepEqual(built.areas, [
    { x: 1, y: 2, width: 10, height: 20, colour: null },
  ]);
});

test('buildAreasFile writes the estimated marker only when it is set', () => {
  const built = buildAreasFile({
    imageName: 'photo.png',
    imageWidth: 400,
    imageHeight: 200,
    areas: [
      { x: 1, y: 2, width: 10, height: 20, colour: '#fe0003', colourEstimated: true },
      { x: 3, y: 4, width: 10, height: 20, colour: '#ffffff', colourEstimated: false },
      { x: 5, y: 6, width: 10, height: 20, colour: '#ffffff' },
    ],
    settings: {},
  });
  assert.deepEqual(built.areas, [
    { x: 1, y: 2, width: 10, height: 20, colour: '#fe0003', colour_estimated: true },
    { x: 3, y: 4, width: 10, height: 20, colour: '#ffffff' },
    { x: 5, y: 6, width: 10, height: 20, colour: '#ffffff' },
  ]);
});

test('buildAreasFile keeps an empty areas list and empty settings', () => {
  assert.deepEqual(
    buildAreasFile({
      imageName: 'photo.png',
      imageWidth: 400,
      imageHeight: 200,
      areas: [],
      settings: {},
    }),
    {
      schema_version: 1,
      image: { name: 'photo.png', width: 400, height: 200 },
      areas: [],
      settings: {},
    },
  );
});

test('parseAreasFile accepts a valid file and normalises colours', () => {
  const result = parse(
    file({
      areas: [
        { x: 0, y: 0, width: 10, height: 10, colour: '#FFF' },
        { x: 20, y: 20, width: 30, height: 40, colour: '12AB00' },
      ],
    }),
  );
  assert.deepEqual(result, {
    ok: true,
    imageName: 'photo.png',
    areas: [
      { x: 0, y: 0, width: 10, height: 10, colour: '#ffffff' },
      { x: 20, y: 20, width: 30, height: 40, colour: '#12ab00' },
    ],
    settings: { threshold: 4.5 },
  });
});

test('parseAreasFile accepts a null colour as not set', () => {
  const result = parse(
    file({
      areas: [
        { x: 0, y: 0, width: 10, height: 10, colour: null },
        { x: 20, y: 20, width: 30, height: 40, colour: '#FFF' },
      ],
    }),
  );
  assert.deepEqual(result, {
    ok: true,
    imageName: 'photo.png',
    areas: [
      { x: 0, y: 0, width: 10, height: 10, colour: null },
      { x: 20, y: 20, width: 30, height: 40, colour: '#ffffff' },
    ],
    settings: { threshold: 4.5 },
  });
});

test('parseAreasFile restores the estimated marker', () => {
  const result = parse(
    file({
      areas: [
        {
          x: 0,
          y: 0,
          width: 10,
          height: 10,
          colour: '#fe0003',
          colour_estimated: true,
        },
      ],
    }),
  );
  assert.deepEqual(result, {
    ok: true,
    imageName: 'photo.png',
    areas: [
      {
        x: 0,
        y: 0,
        width: 10,
        height: 10,
        colour: '#fe0003',
        colourEstimated: true,
      },
    ],
    settings: { threshold: 4.5 },
  });
});

test('parseAreasFile treats colour_estimated false as user-set', () => {
  const result = parse(
    file({
      areas: [
        {
          x: 0,
          y: 0,
          width: 10,
          height: 10,
          colour: '#ffffff',
          colour_estimated: false,
        },
      ],
    }),
  );
  assert.deepEqual(result, {
    ok: true,
    imageName: 'photo.png',
    areas: [{ x: 0, y: 0, width: 10, height: 10, colour: '#ffffff' }],
    settings: { threshold: 4.5 },
  });
});

test('parseAreasFile treats a missing colour_estimated as user-set', () => {
  const result = parse(
    file({
      areas: [{ x: 0, y: 0, width: 10, height: 10, colour: '#ffffff' }],
    }),
  );
  assert.deepEqual(result.areas, [
    { x: 0, y: 0, width: 10, height: 10, colour: '#ffffff' },
  ]);
});

test('parseAreasFile rejects a non-boolean colour_estimated', () => {
  for (const value of ['yes', 1, null, {}]) {
    assert.deepEqual(
      parse(
        file({
          areas: [
            {
              x: 0,
              y: 0,
              width: 10,
              height: 10,
              colour: '#ffffff',
              colour_estimated: value,
            },
          ],
        }),
      ),
      {
        ok: false,
        error:
          `Area 1 has an invalid colour_estimated value ${JSON.stringify(
            value,
          )}. Use true or false.`,
      },
    );
  }
});

test('parseAreasFile rejects an estimated colour with no colour', () => {
  assert.deepEqual(
    parse(
      file({
        areas: [
          {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
            colour: null,
            colour_estimated: true,
          },
        ],
      }),
    ),
    {
      ok: false,
      error: 'Area 1 says its colour is estimated but has no colour.',
    },
  );
});

test('buildAreasFile writes the suggested marker only when it is set', () => {
  const built = buildAreasFile({
    imageName: 'photo.png',
    imageWidth: 400,
    imageHeight: 200,
    areas: [
      {
        x: 1,
        y: 2,
        width: 10,
        height: 20,
        colour: '#fe0003',
        colourSuggested: true,
      },
      {
        x: 3,
        y: 4,
        width: 10,
        height: 20,
        colour: '#ffffff',
        colourSuggested: false,
      },
      { x: 5, y: 6, width: 10, height: 20, colour: '#ffffff' },
    ],
    settings: {},
  });
  assert.deepEqual(built.areas, [
    {
      x: 1,
      y: 2,
      width: 10,
      height: 20,
      colour: '#fe0003',
      colour_suggested: true,
    },
    { x: 3, y: 4, width: 10, height: 20, colour: '#ffffff' },
    { x: 5, y: 6, width: 10, height: 20, colour: '#ffffff' },
  ]);
});

test('parseAreasFile restores the suggested marker', () => {
  const result = parse(
    file({
      areas: [
        {
          x: 0,
          y: 0,
          width: 10,
          height: 10,
          colour: '#fe0003',
          colour_suggested: true,
        },
      ],
    }),
  );
  assert.deepEqual(result, {
    ok: true,
    imageName: 'photo.png',
    areas: [
      {
        x: 0,
        y: 0,
        width: 10,
        height: 10,
        colour: '#fe0003',
        colourSuggested: true,
      },
    ],
    settings: { threshold: 4.5 },
  });
});

test('parseAreasFile treats colour_suggested false as user-set', () => {
  const result = parse(
    file({
      areas: [
        {
          x: 0,
          y: 0,
          width: 10,
          height: 10,
          colour: '#ffffff',
          colour_suggested: false,
        },
      ],
    }),
  );
  assert.deepEqual(result, {
    ok: true,
    imageName: 'photo.png',
    areas: [{ x: 0, y: 0, width: 10, height: 10, colour: '#ffffff' }],
    settings: { threshold: 4.5 },
  });
});

test('parseAreasFile rejects a non-boolean colour_suggested', () => {
  for (const value of ['yes', 1, null, {}]) {
    assert.deepEqual(
      parse(
        file({
          areas: [
            {
              x: 0,
              y: 0,
              width: 10,
              height: 10,
              colour: '#ffffff',
              colour_suggested: value,
            },
          ],
        }),
      ),
      {
        ok: false,
        error:
          `Area 1 has an invalid colour_suggested value ${JSON.stringify(
            value,
          )}. Use true or false.`,
      },
    );
  }
});

test('parseAreasFile rejects a suggested colour with no colour', () => {
  assert.deepEqual(
    parse(
      file({
        areas: [
          {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
            colour: null,
            colour_suggested: true,
          },
        ],
      }),
    ),
    {
      ok: false,
      error: 'Area 1 says its colour is suggested but has no colour.',
    },
  );
});

test('parseAreasFile still rejects a missing colour', () => {
  assert.deepEqual(
    parse(file({ areas: [{ x: 0, y: 0, width: 10, height: 10 }] })),
    {
      ok: false,
      error:
        'Area 1 has an invalid colour undefined. Use a hex colour such as #ffffff.',
    },
  );
});

test('parseAreasFile accepts an empty areas list', () => {
  const result = parse(file({ areas: [] }));
  assert.equal(result.ok, true);
  assert.deepEqual(result.areas, []);
});

test('parseAreasFile rejects malformed JSON', () => {
  assert.deepEqual(parse('{ not json'), {
    ok: false,
    error: 'The file is not valid JSON. Choose an areas file saved by this page.',
  });
});

test('parseAreasFile rejects a non-object document', () => {
  assert.deepEqual(parse('[]'), {
    ok: false,
    error: 'The file must contain a JSON object.',
  });
});

test('parseAreasFile rejects an unknown schema version', () => {
  assert.deepEqual(parse(file({ schema_version: 2 })), {
    ok: false,
    error: 'Unsupported schema version 2. This page reads version 1.',
  });
});

test('parseAreasFile rejects a missing image block', () => {
  assert.deepEqual(parse(file({ image: undefined })), {
    ok: false,
    error: 'The file is missing its image details.',
  });
});

test('parseAreasFile rejects invalid image dimensions', () => {
  for (const image of [
    { name: 'photo.png', width: 0, height: 200 },
    { name: 'photo.png', width: 400.5, height: 200 },
    { name: 'photo.png', width: '400', height: 200 },
  ]) {
    assert.deepEqual(parse(file({ image })), {
      ok: false,
      error: 'The file has an invalid image width or height.',
    });
  }
});

test('parseAreasFile rejects a different image size', () => {
  assert.deepEqual(
    parse(file({ image: { name: 'photo.png', width: 401, height: 200 } })),
    {
      ok: false,
      error:
        'This file is for a 401 by 200 image, but the loaded image is 400 by ' +
        '200. Load the matching image and try again.',
    },
  );
});

test('parseAreasFile rejects a missing areas list', () => {
  assert.deepEqual(parse(file({ areas: undefined })), {
    ok: false,
    error: 'The file is missing its areas list.',
  });
});

test('parseAreasFile rejects an area that is not an object', () => {
  assert.deepEqual(parse(file({ areas: [42] })), {
    ok: false,
    error: 'Area 1 is not an object.',
  });
});

test('parseAreasFile rejects non-integer geometry', () => {
  assert.deepEqual(
    parse(file({ areas: [{ x: 0.5, y: 0, width: 10, height: 10, colour: '#fff' }] })),
    {
      ok: false,
      error: 'Area 1 must have whole-number x, y, width and height.',
    },
  );
});

test('parseAreasFile rejects a zero-size box', () => {
  assert.deepEqual(
    parse(file({ areas: [{ x: 0, y: 0, width: 0, height: 10, colour: '#fff' }] })),
    {
      ok: false,
      error: 'Area 1 must be at least 1 pixel wide and high.',
    },
  );
});

test('parseAreasFile rejects a box outside the image', () => {
  const cases = [
    { x: -1, y: 0, width: 10, height: 10 },
    { x: 0, y: -1, width: 10, height: 10 },
    { x: 395, y: 0, width: 10, height: 10 },
    { x: 0, y: 195, width: 10, height: 10 },
  ];
  for (const box of cases) {
    assert.deepEqual(
      parse(file({ areas: [{ ...box, colour: '#fff' }] })),
      {
        ok: false,
        error:
          `Area 1 at x ${box.x}, y ${box.y}, ${box.width} by ${box.height} ` +
          'is outside the 400 by 200 image.',
      },
    );
  }
});

test('parseAreasFile rejects an invalid colour', () => {
  assert.deepEqual(
    parse(file({ areas: [{ x: 0, y: 0, width: 10, height: 10, colour: '#ggg' }] })),
    {
      ok: false,
      error:
        'Area 1 has an invalid colour "#ggg". Use a hex colour such as #ffffff.',
    },
  );
});

test('parseAreasFile treats a missing settings block as empty', () => {
  const result = parse(file({ settings: undefined }));
  assert.equal(result.ok, true);
  assert.deepEqual(result.settings, {});
});

test('an outlined area round-trips, with or without a colour', () => {
  const area = { x: 1, y: 2, width: 10, height: 20 };
  const built = buildAreasFile({
    imageName: 'photo.png',
    imageWidth: 400,
    imageHeight: 200,
    areas: [
      { ...area, colour: '#ffffff', outlined: true },
      { ...area, colour: null, outlined: true },
      { ...area, colour: '#ffffff', outlined: false },
    ],
    settings: {},
  });
  assert.deepEqual(built.areas, [
    { ...area, colour: '#ffffff', outlined: true },
    { ...area, colour: null, outlined: true },
    { ...area, colour: '#ffffff' },
  ]);
  assert.deepEqual(parse(file({ areas: built.areas })).areas, built.areas);
});

test('parseAreasFile rejects a non-boolean outlined value', () => {
  const result = parse(
    file({
      areas: [
        { x: 0, y: 0, width: 10, height: 10, colour: '#ffffff', outlined: 'yes' },
      ],
    }),
  );
  assert.deepEqual(result, {
    ok: false,
    error: 'Area 1 has an invalid outlined value "yes". Use true or false.',
  });
});

// Rotated areas (docs/ROTATION-DESIGN.md section 1). The angle is optional and
// additive at schema_version 1: missing means 0, it is saved only when it is
// not 0, and -180 and 180 are the same turn.

function withAngle(angle) {
  return file({
    areas: [{ x: 0, y: 0, width: 10, height: 10, colour: '#ffffff', angle }],
  });
}

// In memory an area at angle 0 has no `angle` key, like the other optional
// markers, so an upright area is exactly today's object.
const UPRIGHT = { x: 0, y: 0, width: 10, height: 10, colour: '#ffffff' };

test('parseAreasFile loads a missing angle as 0', () => {
  assert.deepEqual(parse(file()).areas, [UPRIGHT]);
});

test('parseAreasFile loads angle 0 as 0', () => {
  assert.deepEqual(parse(withAngle(0)).areas, [UPRIGHT]);
});

test('parseAreasFile loads a valid angle and both ends of the range', () => {
  for (const [angle, expected] of [
    [30, 30],
    [-45.5, -45.5],
    [180, 180],
    [-180, 180],
  ]) {
    const result = parse(withAngle(angle));
    assert.equal(result.ok, true, String(angle));
    assert.equal(result.areas[0].angle, expected, String(angle));
  }
});

test('parseAreasFile rejects an angle that is not a number', () => {
  for (const [angle, shown] of [
    ['30', '"30"'],
    [null, 'null'],
    [true, 'true'],
  ]) {
    assert.deepEqual(parse(withAngle(angle)), {
      ok: false,
      error: `Area 1 has an angle of ${shown}. Use a number of degrees from -180 to 180.`,
    });
  }
});

test('parseAreasFile rejects an angle outside -180 to 180', () => {
  // 1e309 is written into the JSON text by hand: JSON.parse reads it as
  // Infinity, and JSON.stringify could not write it.
  const infinite = file().replace('"colour":"#ffffff"', '"colour":"#ffffff","angle":1e309');
  for (const [text, shown] of [
    [withAngle(-180.5), '-180.5'],
    [withAngle(181), '181'],
    [infinite, 'Infinity'],
  ]) {
    assert.deepEqual(parse(text), {
      ok: false,
      error: `Area 1 has an angle of ${shown}. Use a number of degrees from -180 to 180.`,
    });
  }
});

test('parseAreasFile names the area with the bad angle', () => {
  const good = { x: 0, y: 0, width: 10, height: 10, colour: '#ffffff' };
  const result = parse(
    file({ areas: [good, { ...good, x: 20 }, { ...good, x: 40, angle: 200 }] }),
  );
  assert.deepEqual(result, {
    ok: false,
    error: 'Area 3 has an angle of 200. Use a number of degrees from -180 to 180.',
  });
});

test('an angle is saved only when it is not 0 and round-trips', () => {
  const area = { x: 1, y: 2, width: 10, height: 20, colour: '#ffffff' };
  const built = buildAreasFile({
    imageName: 'photo.png',
    imageWidth: 400,
    imageHeight: 200,
    areas: [
      { ...area, angle: 0 },
      { ...area, x: 50, angle: 30 },
      { ...area, x: 100 },
    ],
    settings: {},
  });
  assert.equal(built.schema_version, 1);
  assert.deepEqual(built.areas, [
    area,
    { ...area, x: 50, angle: 30 },
    { ...area, x: 100 },
  ]);
  assert.deepEqual(parse(file({ areas: built.areas })).areas, built.areas);
});

const gradientArea = {
  x: 0,
  y: 0,
  width: 10,
  height: 10,
  colour: null,
  gradient: { from: '#ffffff', to: '#ffcc00', direction: 'top_to_bottom' },
};

test('a gradient round-trips in place of a colour', () => {
  const loaded = parse(
    file({
      areas: [
        {
          ...gradientArea,
          gradient: { from: 'FFF', to: '#FFCC00', direction: 'top_to_bottom' },
          outlined: true,
        },
      ],
    }),
  );
  assert.equal(loaded.ok, true, loaded.error);
  assert.deepEqual(loaded.areas, [{ ...gradientArea, outlined: true }]);
  const built = buildAreasFile({
    imageName: 'photo.png',
    imageWidth: 400,
    imageHeight: 200,
    areas: loaded.areas,
    settings: {},
  });
  assert.deepEqual(built.areas, [{ ...gradientArea, outlined: true }]);
  assert.equal(built.schema_version, 1);
});

test('a colour set later takes the place of a loaded gradient', () => {
  const built = buildAreasFile({
    imageName: 'photo.png',
    imageWidth: 400,
    imageHeight: 200,
    areas: [{ ...gradientArea, colour: '#000000' }],
    settings: {},
  });
  assert.deepEqual(built.areas, [
    { x: 0, y: 0, width: 10, height: 10, colour: '#000000' },
  ]);
});

test('parseAreasFile accepts every direction of a gradient', () => {
  for (const direction of [
    'top_to_bottom',
    'left_to_right',
    'bottom_to_top',
    'right_to_left',
  ]) {
    const gradient = { ...gradientArea.gradient, direction };
    const loaded = parse(file({ areas: [{ ...gradientArea, gradient }] }));
    assert.equal(loaded.ok, true, loaded.error);
    assert.equal(loaded.areas[0].gradient.direction, direction);
  }
});

test('parseAreasFile rejects a colour and a gradient together', () => {
  const loaded = parse(
    file({ areas: [{ ...gradientArea, colour: '#ffffff' }] }),
  );
  assert.equal(loaded.ok, false);
  assert.equal(
    loaded.error,
    'Area 1 has both a colour and a gradient. Use one of them.',
  );
});

test('parseAreasFile rejects an invalid gradient', () => {
  for (const gradient of [
    null,
    'white',
    {},
    { ...gradientArea.gradient, direction: 'down' },
    { ...gradientArea.gradient, from: 'white' },
    { from: '#ffffff', direction: 'top_to_bottom' },
  ]) {
    const loaded = parse(file({ areas: [{ ...gradientArea, gradient }] }));
    assert.equal(loaded.ok, false, JSON.stringify(gradient));
    assert.match(loaded.error, /^Area 1 has an invalid gradient /);
    assert.match(loaded.error, /top_to_bottom/);
  }
});

test('every corpus areas file loads and saves back byte for byte', () => {
  const dir = path.join(
    path.dirname(fileURLToPath(import.meta.url)),
    '../../../tests/corpus/real',
  );
  const names = readdirSync(dir).filter((name) => name.endsWith('.areas.json'));
  assert.equal(names.length > 0, true);
  for (const name of names) {
    const text = readFileSync(path.join(dir, name), 'utf8');
    const { image } = JSON.parse(text);
    const result = parseAreasFile(text, {
      imageWidth: image.width,
      imageHeight: image.height,
      parseColour,
    });
    assert.equal(result.ok, true, name);
    const saved = buildAreasFile({
      imageName: result.imageName,
      imageWidth: image.width,
      imageHeight: image.height,
      areas: result.areas,
      settings: result.settings,
    });
    assert.equal(`${JSON.stringify(saved, null, 2)}\n`, text, name);
  }
});

test('hasUnusedSettings finds a removed setting that is not the default', () => {
  const defaults = {
    threshold: 4.5,
    text_tolerance: 12,
    edge_radius: 2,
    max_failing_pct: 5,
    max_text_share: 0.4,
  };
  assert.equal(hasUnusedSettings({}, defaults), false);
  assert.equal(hasUnusedSettings(defaults, defaults), false);
  // The large-text setting is still used.
  assert.equal(hasUnusedSettings({ threshold: 3 }, defaults), false);
  assert.equal(hasUnusedSettings({ text_tolerance: 20 }, defaults), true);
  assert.equal(hasUnusedSettings({ edge_radius: 0 }, defaults), true);
  assert.equal(hasUnusedSettings({ max_failing_pct: 100 }, defaults), true);
  assert.equal(hasUnusedSettings({ max_text_share: 1 }, defaults), true);
  // Never used before either.
  assert.equal(hasUnusedSettings({ max_failing_pct: '100' }, defaults), false);
});
