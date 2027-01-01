# Manual test on 11 real thumbnails

Adam made 11 pictures from his own photos with added text (1280x720, Anton) and checked each one by hand on the page.
The pictures stay on his machine and are never copied or committed, so each is described only by a label and numbers.
Recorded 2026-12-24.

"Typical" is the median contrast ratio, "worst" is the worst single pixel, and "failing" is the share of the background next
to the text that is below the required ratio.

| Picture | Text colour | Result | Numbers and notes |
|---|---|---|---|
| 1: plain light text on a dark sky | Right | PASS | PNG and JPEG differ by 0.01:1 |
| 2: plain dark text on a bright photo | Right | CAN'T CONFIRM (too close to call) | Typical 5.53:1, worst 4.62:1, 0% failing. See [the diagnosis](archive/IMAGE2-TOO-CLOSE-DIAGNOSIS.md) |
| 3: white text with a black outline | Right | CAN'T CONFIRM (outline policy) | With the colour typed: typical 14.59:1, worst 1.61:1 |
| 4: yellow text with a soft shadow | Right (1 level off) | PASS | Typical 9.47:1, worst 6.40:1. Ticking the shadow box gives CAN'T CONFIRM |
| 4b: white text with a strong shadow on a pale sky | Not recorded | CAN'T CONFIRM (the page found the shadow) | Typical 4.49:1, worst 1.87:1, 50.03% failing. The same text without the shadow: typical 2.09:1 |
| 5: gradient text, red to orange | Found as a gradient | FAIL | 2.96:1 at the weak end; a hand estimate gives about 3.1:1 |
| 6: two lines in two colours | Both right | PASS | Two boxes, one for each line |
| 7: small caption on a photo of a building | Right (caption) | FAIL (caption, a real failure) | Typical 1.96:1. Two false boxes on windows and doors. See [the diagnosis](archive/FALSE-BOXES-DIAGNOSIS.md) |
| 8: clear pass | Not recorded | PASS (right) | |
| 9: clear fail | Not recorded | FAIL (right) | |
| 10: text across a busy background | Right | FAIL | Typical 6.87:1, worst 1.02:1, 26.72% failing |

## Summary

- 11 pictures, with no wrong PASS or FAIL on the added text.
- The colour was right on all that were estimated.
- The gaps are outlined text, false boxes and cautious CAN'T CONFIRM results.
