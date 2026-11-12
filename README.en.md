# Cope Clock

A small widget for the corner of your Windows desktop that shows what you have earned today, second by second.

[简体中文](README.md) | English | [日本語](README.ja.md)

<img src="docs/images/niuma-mini-en.png" height="160"> <img src="docs/images/niuma-panel-en.png" height="360">

It is 3:17 in the afternoon. Lunch is still sitting on you and there are more than two hours to go. You check the clock in the corner, put your head down and work for what feels like a long time, then look up again. 3:21.

This is usually when the question arrives: what exactly am I sitting here for.

Money, obviously. But pay shows up once a month, and for the rest of the month it has nothing to do with the spreadsheet in front of you that refuses to be finished. The work happens now and the money happens later, and across that gap it is easy to feel you are sitting here for nothing.

Cope Clock shrinks the gap to one second. It takes your monthly pay and your working hours, works out what this particular second is worth, and keeps the running total in a corner of your screen.

## Earned by the second

The mini view is a coin and one large number: what you have made so far today. Beside it is how much of the working day is behind you, and below it the time left until you can leave.

It does not make the afternoon shorter. But when you check the time, you now see the money moving too. Go and refill your water, and the number is a little bigger when you get back. Sit through a meeting that did not need you, and at least it was not for nothing.

Open the panel for your hourly rate, a timeline of the day, and the total for the month.

## Quitting time, still here

When your hours end, a small box appears above the window: "Still at it?"

Your colleagues will not ask, and your boss certainly will not. You may as well answer honestly.

"Paid", and you pick a multiplier and the number keeps climbing. "Unpaid", and the number stops, the card turns black, and it shows how long you have worked for free today and how much you have donated to your boss.

It will not tell you to go home and it will not take the matter up with your manager. It keeps the ledger. Knowing what you gave away is slightly better than not knowing.

Some days go the other way. The work is finished, or you are. Click the "At it" pill in the corner and choose "Off now".

## Dangle a carrot

A number that only goes up gets dull after a while. So the panel keeps one more row, for a wish.

Give it a name and a price. It need not be grand: a better chair, the trip you have been not taking for two years. From the moment you set it, everything you earn counts toward it. The bar creeps along and the row tells you how long is left.

So the extra afternoon at your desk did something for someone else's report, and it also moved the carrot a little closer. On the day you get there, the window throws a handful of coins and the row reads "Carrot eaten".

## The rest

If you were too busy to open it one day, the next launch asks whether you worked, and a yes is added at full pay. You did the work, and forgetting to open a widget should not erase it.

It knows public holidays and make-up workdays, on either the Chinese or the Japanese calendar, and reminds you three days before a holiday. Something to look forward to is part of the pay. The interface comes in Chinese, Japanese and English.

It is small. Built on the author's own Rust toolkit, [windows-widget-kit](https://github.com/Simohara/windows-widget-kit), it is one packed exe of about 350 KB with no installer and no runtime, takes 13 to 17 MB of memory, and draws its text with the system's ClearType.

## Get it and run it

Download the zip from [Releases](https://github.com/Simohara/niuma/releases/latest), unzip it into a folder you can write to, and double-click `niuma.exe`. There is no installer and no runtime. On first run it restores the full program in place, so the file grows. `niuma-holidays.exe`, which updates the holiday data, just stays next to it.

To build it yourself you need Windows, the Rust MSVC toolchain, Python and sh. The toolkit is a git submodule, so clone with `--recursive`:

```sh
git clone --recursive https://github.com/Simohara/niuma
cd niuma
sh tools/build.sh
```

The two exes appear in the repository root.

The full [user manual](docs/使用说明.md) and the [developer guide](docs/开发手册.md) are both in Chinese.
