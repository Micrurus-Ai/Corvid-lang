# Changing something inside something else

`orders[i].lines[0].count += 1` changes the count where it is, and every name for that order sees it. It now works in a built program as it does under `corvid run`. So does adding to a text in a list or a map: `notes[0] += "!"`.
