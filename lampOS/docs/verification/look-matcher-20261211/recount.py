"""LAMP_LOOK_ASKED_FORCED's matcher figures, counted again from heard-lines.tsv
and scenes.tsv beside this file (see README.md): python3 recount.py

A look question is caught when any line heard for its scene is forced; N is the
look scenes with a line heard. The no-look and other lines are counted a line.
"""
import csv
import os

here = os.path.dirname(os.path.abspath(__file__))


def table(name):
    with open(os.path.join(here, name)) as f:
        return list(csv.DictReader(f, delimiter="\t"))


lines, scenes = table("heard-lines.tsv"), table("scenes.tsv")
yes = lambda value: value == "y"
for run, room in (("run-20261208-1901", "quiet"), ("run-20261208-1332", "busy")):
    mine = [line for line in lines if line["run"] == run]
    look = [line for line in mine if line["should_look"] == "y"]
    look_scenes = {line["scene"] for line in look}

    def caught(column, among=look):
        return len({line["scene"] for line in among if yes(line[column])})

    nolook = [line for line in mine if line["should_look"] == "n"]
    other = [line for line in mine if line["should_look"] == "-"]
    print(f"{room} ({run}): look questions caught, of {len(look_scenes)} heard:")
    print(f"  as heard {caught('forced_as_heard')}, with lamp-name's hearing where the journal shows it "
          f"{caught('forced_journal_hearing')}, on every line {caught('forced_every_line')}")
    for label, among in (("no-look lines", nolook), ("other lines", other)):
        forced = sum(yes(line["forced_every_line"]) for line in among)
        print(f"  {label} forced, even on every line: {forced} of {len(among)}")
    for call, said in (("man", '"Hey, man."'), ("lynn", '"Hey, Lynn.", "Hey, Len." or "Hey, Lan."')):
        written = [line for line in mine if line["call_written"] == call]
        print(f"  lines written {said}: {sum(line['should_look'] == 'y' for line in written)} for look "
              f"scenes, {sum(line['should_look'] == 'n' for line in written)} for no-look scenes; forced as heard "
              f"{sum(yes(line['forced_as_heard']) for line in written)}, with the hearing "
              f"{sum(yes(line['forced_journal_hearing']) for line in written)}")
    print(f"  NAMED_STAND_INS' cost (look questions caught with only 'man' held to the rule, less with it): "
          f"as heard {caught('forced_as_heard_man_only') - caught('forced_as_heard')}, with the hearing "
          f"{caught('forced_journal_hearing_man_only') - caught('forced_journal_hearing')}")
for should, label in (("y", "look"), ("n", "no-look")):
    mine = [scene for scene in scenes if scene["should_look"] == should]
    print(f"scenes' questions as written, {label}: {sum(yes(s['forced_as_written']) for s in mine)} of {len(mine)} forced")
