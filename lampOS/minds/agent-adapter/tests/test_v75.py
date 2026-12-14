"""V7.5 offline tests. The HTTP tests always pass a synthetic child binary."""
import os
from concurrent.futures import ThreadPoolExecutor
import http.client
import io
import json
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest.mock import patch
import uuid

import math
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import adapter as a


def bus_sample(count=27):
    """Synthetic bus rows, with the first ten also usable as a smaller snapshot."""
    data = {
        "body/joint_states": dict(name=list(a.JOINTS), position=list(map(math.radians, [0, 30, 60, -10, -20]))),
        "expression/state": dict(enabled=True, asleep=False, warnings=["synthetic warning"], missing=["synthetic missing"]),
        "light/state": dict(on=True, colour="yellow"),
        "room/presence": dict(someone=False, nobody_s=120),
        "voice/mute": dict(muted=False),
        "voice/privacy": dict(permitted=True, physical_muted=False, expires_at_us=1050000),
        "humans/faces/tracked": dict(faces=[dict(facing=True)]),
        "board/state": dict(temperature_c={"synthetic sensor": 41.5, "other sensor": 35}),
        "lamp/health": dict(level="ok", message="hidden status",
                            items=[dict(level="ok", age_ms=10, message="hidden detail")]),
        "tasks/status": dict(tasks=[]),
        "controls/state": dict(enabled=True),
        "controls/touch_state": dict(enabled=True, sources=[dict(active=True, ready=True, held_us=1000)]),
        "speaker/state": dict(volume_raw=60),
        "voice/state": dict(state="ready"),
        "voice/link": dict(connected=True),
        "voice/activity": dict(speaking=True),
        "ears/level": dict(level_db=-30),
        "ears/classes": dict(scores=dict(speech=0.9)),
        "world/state": dict(someone_talking=True),
        "humans/familiar": dict(level="close"),
        "humans/doing": {}, "room/state": {}, "room/activity": {},
        "air/state": {}, "character/energy": {}, "board/heat": {}, "schedule/due": {},
    }
    rows = []
    for topic, payload in list(data.items())[:count]:
        _, source, kind = a.TOPICS[topic]
        header = dict(topic=topic, source=source, type="lamp_msgs/"+kind, at_us=1000000, at_unix_ms=5000)
        rows.append(json.dumps(header)+" "+json.dumps(payload))
    return "\n".join(rows).encode()


STUB = r'''
import json,os,sys,time,uuid
from pathlib import Path
def emit(**obj):
    print(json.dumps(obj),flush=True)
def text(value):
    emit(type="stream_event",event=dict(delta=dict(type="text_delta",text=value)))
def end(value):
    emit(type="result",result=value,subtype="success",session_id=sid)
args=sys.argv[1:]
with Path("argv").open("a") as f:
    print(json.dumps([args,os.getenv("CLAUDE_CODE_SUBAGENT_MODEL"),os.getenv("CLAUDE_CODE_SUBAGENT_MODEL_FORCE"),os.getenv("DISABLE_AUTOUPDATER")]),file=f)
sid=str(uuid.uuid4())
if "--resume" in args:
    sid=args[args.index("--resume")+1]
    mode=Path("mode").read_text()
    if mode!="ok":
        print("unlogged"*3000,file=sys.stderr)
        print("No conversation found with session ID:",sid if mode=="gone" else uuid.uuid4(),file=sys.stderr)
        sys.exit(1)
for line in sys.stdin:
    m=json.loads(line)
    if m["type"]=="control_request":
        Path("interrupt").touch()
        emit(type="control_response",response=dict(request_id=m["request_id"],subtype="success"))
        end("")
        continue
    uid=m["uuid"]
    uuid.UUID(uid)
    with Path("inputs").open("a") as f:print(line.strip(),file=f)
    q=m["message"]["content"][0]["text"].splitlines()[-1]
    if q=="before":
        emit(type="user",uuid=str(uuid.uuid4()),isReplay=True)
        text("outside")
        end("outside")
    if q=="slow":
        emit(type="system",subtype="status",status="compacting")
        time.sleep(.3)
        emit(type="system",subtype="status",status=None)
        time.sleep(1.5)
    if q=="stuck":
        emit(type="system",subtype="status",status="compacting")
        Path("stuck").touch()
        time.sleep(3600)
    if q=="compact":
        emit(type="system",subtype="status",status="compacting")
        time.sleep(.5)
        emit(type="system",subtype="status",status=None)
    emit(type="system",subtype="init",tools=["WebSearch","WebFetch","Task"])
    emit(type="user",uuid=uid,isReplay=True)
    if q=="compact":emit(type="system",subtype="compact_boundary")
    if q=="partial":
        text("hello")
        continue
    if q=="early":continue
    if q=="held":
        while not Path("finish").exists():time.sleep(.005)
        Path("finish").unlink()
    if q=="counts":
        emit(type="assistant",message=dict(content=[dict(type="tool_use",name=n)
            for n in ["WebSearch","WebFetch","Agent","WebSearch"]]))
    text("reply "+q)
    end("reply "+q)
    if q=="batch":
        for i in range(4):
            text("item"+str(i))
            end("item"+str(i))
    if q=="one":
        emit(type="assistant",parent_tool_use_id="inner",message=dict(content=[dict(type="text",text="private")]))
        text("report"*400)
        end("report"*400)
'''

class Base(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory(dir=a.ROOT)
        self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)

    def script(self,name,body):
        p=self.root/name
        p.write_text("#!"+sys.executable+"\n"+body)
        p.chmod(0o700)
        return p

    def wait(self,check,timeout=5):
        end=time.monotonic()+timeout
        while time.monotonic()<end:
            try:
                if check():return
            except (OSError,ValueError,IndexError):
                pass
            time.sleep(.02)
        self.fail("condition timed out")


# The 57 functions the voice declared on the test lamp (#10528, PM 14 Dec 14:27: the 44 served plus the 13 dropped).
VOICE_57 = """
cancel_reminder change_skill desk_time end_role forget_my_face go_to_sleep harness_status light_brighter
light_colour light_cooler light_dimmer light_off light_on light_warmer list_reminders look_at_my_desk make_skill
move_reminder photo_face_no photo_face_yes redo_setup remember_my_face repeat_reminder reports_state reports_stop
service_read service_write services_connected set_reminder set_role set_timer setup_step sign_in_answer
sign_in_computer snooze_reminder stop_looking_at_my_desk take_a_look the_time use_skill volume_down volume_mute
volume_unmute volume_up weather
remember recall forget forget_everything keep_rule list_rules forget_rule
start_agent_task check_agent_task confirm_agent_task stop_agent_task web_search fetch_page
""".split()
SKILL_SCHEMA = {"type": "object", "properties": {"skill": {"type": "string", "enum": ["dance", "fun_fact", "send_email"]}}}


def voice_57():
    """The 57 as the voice declares them, use_skill with its skill list."""
    return [dict(type="function", function=dict(name=n, parameters=SKILL_SCHEMA) if n == "use_skill" else dict(name=n))
            for n in VOICE_57]


ALLOWED = set("""
light_on light_off light_colour light_brighter light_dimmer light_warmer light_cooler
volume_up volume_down volume_mute volume_unmute
set_timer set_reminder repeat_reminder list_reminders cancel_reminder snooze_reminder
take_a_look look_at_my_desk stop_looking_at_my_desk weather the_time use_skill
""".split())

PERMIT={"voice/privacy":dict(permitted=True,physical_muted=False,expires_at_us=1050000),"voice/mute":dict(muted=False)}
FORBIDDEN={"Software mic","Controls","Speaker","Voice","Voice link"}


class Topics(Base):
    def render(self, topics, age=0):
        stats=dict(world_skipped=0)
        raw=b"\n".join(json.dumps({"topic":k,"data":v,"at_us":1000000,"at_unix_ms":5000}).encode() for k,v in topics.items())
        return a.current_fields(a.describe(a.parse_topics(raw,stats,5000),stats),age)

    @patch.object(a,"PERSONAL_STATE",True)
    def test_sample(self):
        raw=[line for line in bus_sample(10).splitlines() if line.startswith(b"{")]
        self.assertEqual(len(raw),10)
        headers=[json.JSONDecoder().raw_decode(line.decode())[0] for line in raw]
        stats=dict(world_skipped=0)
        # Replay each independently at publication to avoid measuring age between captures.
        data={}
        for h,line in zip(headers,raw):
            data.update(a.parse_topics(line,stats,h["at_unix_ms"]))
        self.assertEqual(len(data),10)
        self.assertEqual(stats["world_skipped"],0)
        lines=a.current_fields(a.describe(data,stats),0)
        self.assertEqual(list(lines["Angles"].values()),["0°","30°","60°","-10°","-20°"])
        self.assertNotIn("Posture",lines)
        self.assertIn("120s",lines["Presence"].values())
        self.assertIn("yellow",lines["Light"].values())
        self.assertIn("awake",lines["Intent"].values())
        now=headers[3]["at_unix_ms"]
        bad=[json.dumps(dict(headers[0],at_unix_ms=now-4001)).encode()+b' {}',
             b'{broken',b'tool error',b'{"topic":"light/state","data":1}',
             b'{"topic":"body/joint_states","data":{"position":[2]}}',raw[2]]
        lines=a.describe(a.parse_topics(b"\n".join(bad),stats,now),stats)
        self.assertEqual(stats["world_skipped"],5)
        self.assertNotIn("Angles",lines)
        self.assertIn("Light",lines)

    def test_synthetic_snapshot(self):
        raw=bus_sample()
        headers=[json.JSONDecoder().raw_decode(line.decode())[0] for line in raw.splitlines()]
        self.assertEqual(len(headers),27)
        now=max(h["at_unix_ms"] for h in headers)
        stats=dict(world_skipped=0)
        topics=a.parse_topics(raw,stats,now)
        self.assertEqual(len(topics)+stats["world_skipped"],27)
        facts=a.describe(topics,stats)
        current=a.current_fields(facts,0)
        hottest=max(topics["board/state"][0]["temperature_c"].values())
        self.assertTrue(current["Board"]["hottest"]==f"{round(hottest,1)}°C")
        self.assertNotIn("Recognised present",current)
        self.assertTrue({"Angles","Presence","Faces","Health","Light"}<=set(current))
        # Check against the synthetic withheld fields without logging any of it.
        content=json.dumps(facts)
        e=topics["expression/state"][0]
        h=topics["lamp/health"][0]
        hidden=e["warnings"]+e["missing"]+[h["message"]]+[i["message"] for i in h["items"]]
        self.assertFalse(any(v and len(v)>8 and json.dumps(v)[1:-1] in content for v in hidden))
        self.assertFalse(any(x in content for x in topics["board/state"][0]["temperature_c"]))

    def test_capture_ages(self):
        sample=bus_sample()
        raw=[]
        now=int(time.time()*1000)
        for row in sample.decode().splitlines():
            h,end=json.JSONDecoder().raw_decode(row)
            raw.append(json.dumps(dict(h,at_unix_ms=now))+row[end:])
        self.assertEqual(len(raw),27)
        counts=dict(world_skipped=0)
        facts=a.describe(a.parse_topics("\n".join(raw).encode(),counts,now),counts)
        cache=a.WorldCache()
        prev={}
        with patch.object(a,"world",cache),patch.object(a,"WORLD_READER","offline"),patch.object(a,"monotonic",return_value=50):
            for age in (0,3,5,15,21):
                cache.latest=(50-age,facts,0,100)
                stats={}
                block=a.world_view([],{},stats)
                delta=a.world_view([],prev,{})
                self.assertEqual(stats["world_age_ms"],age*1000)
                for bad in ("Human speech detected now","Sound","Touch ","base held","head active","talking recently","lease"):
                    self.assertFalse(bad in block or bad in delta)
                self.assertEqual(stats["world_failed"],int(age>=20))
                if age==21:
                    self.assertTrue(len(block.splitlines())==len(delta.splitlines())==3)
                    continue
                self.assertTrue(all(x in block for x in ("Angles:","Light:","Presence:","Faces:")))
                self.assertTrue(all(k.replace("_"," ") in block for k in a.JOINTS) and block.count("°")>=5)
                for result in (block,delta):
                    self.assertEqual("State read " in result,age>3)
                    if age>3:self.assertTrue(f"State read {age} s ago." in result)
                if age:self.assertTrue(len(delta.splitlines())==3+int(age>3))

    def test_capture_permissions(self):
        raw=bus_sample()
        source=[]
        for row in raw.splitlines():
            h,end=json.JSONDecoder().raw_decode(row.decode())
            source.append((h,json.loads(row.decode()[end:])))
        self.assertEqual(len(source),27)
        now=max(h["at_unix_ms"] for h,d in source)
        cache=a.WorldCache()
        def read(which):
            rows=[]
            for h,d in source:
                if h["topic"]=="voice/privacy":
                    if which=="absent":continue
                    if which=="expired":h=dict(h,at_unix_ms=0)
                    if which=="physical":d=dict(d,physical_muted=True)
                    if which=="denied":d=dict(d,permitted=False)
                    if which=="missing flag":d=dict(permitted=True)
                    if which=="numeric":d=dict(permitted=1,physical_muted=0)
                if h["topic"]=="voice/mute":
                    if which=="software":d=dict(d,muted=True)
                    if which=="missing mute":continue
                rows.append(json.dumps(h)+" "+json.dumps(d))
            counts=dict(world_skipped=0)
            topics=a.parse_topics("\n".join(rows).encode(),counts,now)
            if which=="original":
                self.assertTrue({"voice/mute","voice/state","voice/link","speaker/state","controls/state"}<=topics.keys())
            if which=="expired":self.assertTrue("voice/privacy" not in topics and counts["world_skipped"]>0)
            facts=a.describe(topics,counts)
            self.assertFalse(FORBIDDEN.intersection(facts))
            cache.latest=(time.monotonic(),facts,0,100)
        with patch.object(a,"world",cache),patch.object(a,"WORLD_READER","offline"):
            for opt in (False,True):
                with patch.object(a,"PERSONAL_STATE",opt):
                    messages=[dict(role="system",content=a.ROOM+" private canary")]
                    for which in ("original","physical","denied","software","absent","expired","missing mute","missing flag","numeric"):
                        with self.subTest(mode=opt,case=which):
                            read(which)
                            block=a.world_view(messages,{}, {})
                            self.assertTrue(all(k in block for k in ("Angles:","Light:")))
                            self.assertFalse(any(k+":" in block for k in FORBIDDEN))
                            if which=="original":
                                self.assertTrue("Presence:" in block and "Faces:" in block)
                            else:
                                self.assertFalse(any(k in block for k in ("Presence:","Faces:","Acoustics:","Desk:",
                                    "Observed:","Recognised present:","people in view","facing lamp","conversation open","private canary")))
                    previous={k:{"":"old"} for k in FORBIDDEN}
                    read("original")
                    first=a.world_view(messages,previous,{"fresh":True})
                    read("denied")
                    second=a.world_view(messages,previous,{})
                    third=a.world_view(messages,previous,{})
                    self.assertTrue("Presence:" in first and second.count("Presence: unknown")==1 and "Presence:" not in third)
                    self.assertFalse(any(k+":" in first+second+third for k in FORBIDDEN))

    def test_summary_and_personal_gate(self):
        topics={**PERMIT,"world/state":dict(people_in_view=1,facing_lamp=1,conversation_open=True,muted=False,
            quiet_hours=True,tasks_running=0),"tasks/status":dict(tasks=[]),"humans/familiar":dict(level="close"),
            "humans/doing":dict(last="eating"),"room/activity":dict(state="away"),"room/presence":dict(someone=True),
            "room/state":dict(state="quiet"),"humans/faces/tracked":dict(faces=[dict(facing=True,speaking=dict(state="speaking"))])}
        cache=a.WorldCache()
        with patch.object(a,"world",cache),patch.object(a,"WORLD_READER","offline"):
            for opt in (False,True):
                prev={}
                with patch.object(a,"PERSONAL_STATE",opt):
                    def view(allowed):
                        t=dict(topics)
                        if not allowed:t.pop("voice/privacy")
                        counts=dict(world_skipped=0)
                        raw=b"\n".join(json.dumps(dict(topic=k,data=v,at_us=1000000,at_unix_ms=5000)).encode() for k,v in t.items())
                        cache.latest=(time.monotonic(),a.describe(a.parse_topics(raw,counts,5000),counts),0,10)
                        return a.world_view([],prev,{})
                    one=view(True)
                    two=view(False)
                    three=view(False)
                    for k in ("people in view","facing lamp","conversation open"):
                        self.assertIn(k,one)
                        self.assertIn(k+" unknown",two)
                        self.assertNotIn(k,three)
                    for k in ("Recognised present","Observed","Desk"):
                        self.assertEqual(k in one,opt)
                        self.assertEqual(k+": unknown" in two,opt)
                        self.assertNotIn(k,three)
                    for k in ("Acoustics","Faces","Presence"):
                        self.assertIn(k+": unknown",two)
                        self.assertNotIn(k,three)
                    self.assertNotIn("muted",one+two+three)
                    self.assertNotIn("visual speech cue",one)
                    self.assertIn("quiet hours yes",two)
                    self.assertIn("tasks running 0",two)
                    self.assertEqual(len(three.splitlines()),3)

    def test_private_deltas(self):
        self.assertFalse(a.PERSONAL_STATE)
        cache=a.WorldCache()
        def sequence(opt,control):
            prev={}
            blocks=[]
            with patch.object(a,"PERSONAL_STATE",opt),patch.object(a,"world",cache),patch.object(a,"WORLD_READER","offline"):
                for step in range(3):
                    topics={**PERMIT,"humans/faces/tracked":dict(faces=[{}]),"room/presence":dict(someone=False)}
                    messages=[]
                    if not control and step<2:
                        topics.update({"humans/familiar":dict(level="close"),
                                       "humans/doing":dict(last=["eating","drinking"][step]),
                                       "room/activity":dict(state=["at_desk","away"][step])})
                        topics["room/presence"].update(nobody_s=2+step,by=["voice","face"][step])
                        messages=[dict(role="system",content=a.ROOM+[" rug"," mat"][step])]
                    counts=dict(world_skipped=0)
                    raw=b"\n".join(json.dumps(dict(topic=k,data=v,at_us=1000000,at_unix_ms=0)).encode() for k,v in topics.items())
                    cache.latest=(time.monotonic(),a.describe(a.parse_topics(raw,counts,0),counts),0,100)
                    blocks.append(a.world_view(messages,prev,{}).encode())
            return blocks
        with patch.object(a.time,"strftime",return_value="fixed"):
            normal=sequence(False,False)
            self.assertEqual(normal,sequence(False,True))
            personal=sequence(True,False)
            for x,y in zip(personal,sequence(True,True)):
                self.assertNotEqual(x,y)
            for key in (b"Recognised present",b"Observed",b"Desk",b"without evidence",b"by ",b"Room note"):
                self.assertNotIn(key,b"".join(normal))
                self.assertIn(key,personal[0])
                self.assertIn(key,personal[2])
            self.assertIn(b"Presence: no recent evidence\n",normal[0])
            self.assertIn(b"drinking",personal[1])
            self.assertIn(b"Room note: unknown",personal[2])

    def test_whitelist(self):
        marker="PRIVATE-DATA"
        topics={k:dict(id=marker,name=marker,sequence=marker,extra=marker) for k in a.TOPICS}
        topics.update({**PERMIT,"unexpected":dict(temperature=marker),"humans/seems":{"kind":"positive"},
            "expression/state":dict(enabled=True,asleep=True,behaviours=[marker],missing=[marker],warnings=[marker]),
            "humans/familiar":dict(level=None),"light/state":dict(on=True,colour=marker),
            "humans/faces/tracked":dict(faces=[dict(facing=True,id=marker,box=marker)]),
            "board/state":dict(temperature_c={marker:63,"b":50}),
            "lamp/health":dict(level="warn",message=marker,missing=[marker],items=[
                dict(level="ok",age_ms=4999,name=marker,message=marker),dict(level="warn",age_ms=5001)]),
            "tasks/status":dict(tasks=[dict(state="working",name=marker)]),
            "schedule/due":dict(enabled=True,ready=True,pending=2,waiting_for_clock=1,text=marker),
            "air/state":dict(temperature=29,humidity=64,feel=marker,co2_ppm=610),
            "voice/state":dict(state=marker),"controls/state":dict(privacy={"muted":True,"id":marker})})
        facts=self.render(topics)
        self.assertNotIn(marker,str(facts))
        self.assertNotIn("positive",str(facts))
        self.assertEqual(facts["Fresh health counts"],{"ok":"1"})
        self.assertEqual(facts,self.render(topics,2))
        self.assertEqual(facts["Jobs"]["active"],"1")
        self.assertEqual(facts["Notices"]["due"],"2")
        self.assertEqual(facts["Board"]["hottest"],"63°C")
        self.assertIn("Inside warm base",facts)
        self.assertEqual(facts["Faces"],dict(seen="1",facing="1"))

    def test_room_and_privacy(self):
        topics={"world/state":dict(people_in_view=1,facing_lamp=1,someone_talking=True,
                 conversation_open=False,tasks_running=2,muted=False,quiet_hours=True),
                "speaker/state":dict(muted=True,volume_raw=66),
                "voice/mute":dict(muted=False),
                "voice/activity":dict(speaking=True),
                "ears/level":dict(level_db=-33,floor_db=-60,own_voice=False),
                "ears/classes":dict(status="scored",own_voice="clear",scores=dict(speech=.7,music=.1,door=.2),
                                    window=dict(end_us=900000,completed_us=990000)),
                "voice/privacy":dict(permitted=True,physical_muted=False,observed_us=990000,expires_at_us=1040000),
                "humans/faces/tracked":dict(faces=[dict(facing=True)]),
                "tasks/status":dict(tasks=[dict(state="installing"),dict(state="starting")]),
                "controls/touch_state":dict(enabled=True,sources=[dict(ready=True,active=True,observed_us=990000,held_us=3000)])}
        f=self.render(topics)
        self.assertEqual(f["Room summary"]["people in view"],"1")
        self.assertEqual(f["Room summary"]["tasks running"],"2")
        self.assertEqual(f["Room summary"]["quiet hours"],"yes")
        self.assertFalse(FORBIDDEN.intersection(f))
        self.assertNotIn("muted",f["Room summary"])
        self.assertEqual(f["Room summary"]["conversation open"],"no")
        self.assertNotIn("talking recently",f["Room summary"])
        for key in ("Human speech detected now","Sound","Sound evidence","Touch 1"):
            self.assertNotIn(key,f)
            self.assertNotIn(key,self.render(topics,101))
        topics.pop("tasks/status")
        topics.pop("humans/faces/tracked")
        topics["voice/privacy"]["permitted"]=False
        f=self.render(topics)
        self.assertEqual(f["Room summary"]["tasks running"],"unknown")
        self.assertEqual(f["Room summary"],{"tasks running":"unknown","quiet hours":"yes"})
        self.assertNotIn("Sound",f)

    def test_cutoffs(self):
        stats=dict(world_skipped=0)
        many=[dict(topic="room/state",at_unix_ms=6999,data={"state":"quiet"}),
              dict(topic="air/state",at_unix_ms=10001,data={}),
              dict(topic="board/state",source="wrong",data={}),
              dict(topic="speaker/state",at_unix_ms=7000,data={"muted":True})]
        rows=a.parse_topics(b"\n".join(json.dumps(x).encode() for x in many),stats,10000)
        self.assertEqual(set(rows),{"speaker/state"})
        self.assertEqual(stats["world_skipped"],3)

    def test_pose(self):
        import math
        t={"body/joint_states":dict(name=list(reversed(a.JOINTS)),position=[0,0,0,math.pi/2,0],commanded=[9]*5)}
        self.assertNotIn("Posture",self.render(t))
        t["body/limits"]=dict(stands=True,joints=[dict(name="shoulder",stand=3072,folded=2048),
                                               dict(name="elbow",stand=2048,folded=2048)])
        self.assertEqual(self.render(t)["Posture"][""],"standing")
        t["body/joint_states"]["position"][3]=0
        self.assertEqual(self.render(t)["Posture"][""],"folded")
        t["body/joint_states"]["position"][3]=.61
        self.assertNotIn("Posture",self.render(t))

    def test_age_delta_budget(self):
        cache=a.WorldCache()
        lines={str(i):{"":("x"*110,20000)} for i in range(25)}
        with patch.object(a,"world",cache),patch.object(a,"WORLD_READER","never-in-turn"):
            stats={"fresh":True}
            prev={}
            with patch.object(a,"snapshot",side_effect=AssertionError):
                cache.latest=(time.monotonic(),lines,2,78.3)
                one=a.world_view([],prev,stats)
                self.assertTrue(700<len(one)<=2000)
                self.assertEqual(stats["world_ms"],78.3)
                self.assertEqual(stats["world_skipped"],2)
                for _ in range(5):
                    two=a.world_view([],prev,{"fresh":False})
                    self.assertLessEqual(len(two),700)
                self.assertEqual(len(two.splitlines()),3)
                cache.latest=(time.monotonic(),dict(lines,light={"":("new",20000)}),0,20)
                self.assertIn("light: new",a.world_view([],prev,stats))
                cache.latest=(time.monotonic()-20,lines,0,12)
                timeout=a.world_view([dict(role="system",content=a.ROOM+" rug")],prev,stats)
                self.assertEqual(len(timeout.splitlines()),3)
                self.assertEqual(len(a.world_view([],prev,stats).splitlines()),3)
                self.assertEqual(stats["world_failed"],1)

    def test_hang_empty_and_no_blocking(self):
        cache=a.WorldCache()
        for code in ("pass","raise SystemExit(1)","import time; time.sleep(30)"):
            with patch.object(a,"WORLD_READER",self.script("reader",code)):
                worker=threading.Thread(target=cache.update)
                worker.start()
                start=time.monotonic()
                cache.view({})
                self.assertLess(time.monotonic()-start,.15)
                worker.join(4)
                self.assertFalse(worker.is_alive())
                stats={}
                self.assertEqual(cache.view(stats),{})
                self.assertEqual(stats["world_failed"],1)
                if "sleep" in code:
                    self.assertTrue(2900<stats["world_ms"]<3800)

    def test_one_retraction_per_lost_field(self):
        cache=a.WorldCache()
        prev={}
        with patch.object(a,"world",cache),patch.object(a,"WORLD_READER","offline"):
            cache.latest=(time.monotonic(),{"Light":{"level":("4",2000),"colour":("green",3000)}},0,10)
            self.assertIn("level 4",a.world_view([],prev,{}))
            cache.latest=(time.monotonic(),{"Light":{"colour":("green",3000)}},0,10)
            self.assertIn("level unknown",a.world_view([],prev,{}))
            self.assertNotIn("unknown",a.world_view([],prev,{}))
            cache.latest=(time.monotonic(),{"Intent":{"":("awake",3000)}},0,10)
            self.assertIn("Light: unknown",a.world_view([],prev,{}))
            self.assertNotIn("unknown",a.world_view([],prev,{}))

    def test_publication_lag(self):
        cache=a.WorldCache()
        stamps=[]
        start=time.monotonic()
        def sample(stats):
            now=time.monotonic()-start
            stamps.append(now)
            return {"light/state":(dict(on=True,colour="blue" if now>=1 else "yellow"),3000,0,None)}
        done=threading.Event()
        with patch.object(a,"stopping",done),patch.object(a,"snapshot",sample):
            worker=threading.Thread(target=cache.run,daemon=True)
            worker.start()
            try:
                self.assertTrue(cache.started.wait(1))
                cache.after_turn()
                time.sleep(.2)
                self.assertEqual(cache.view({})["Light"]["colour"],"yellow")
                cache.after_turn()
                self.wait(lambda:len(stamps)>=3,3)
                self.assertTrue(1.48<=stamps[1]<1.9 and 1.68<=stamps[2]<2.1)
                self.assertEqual(cache.view({})["Light"]["colour"],"blue")
                self.wait(lambda:len(stamps)>=4,10)
                self.assertTrue(9.95<=stamps[3]<11)
                print("reader starts (s)",[round(x,3) for x in stamps])
            finally:
                done.set()
                cache.refresh.set()
                worker.join(1)

    def test_periodic_and_triggered(self):
        cache=a.WorldCache()
        timestamps=[]
        done=threading.Event()
        def update():
            timestamps.append(time.monotonic())
            if len(timestamps)==3:
                done.set()
        with patch.object(a,"stopping",done),patch.object(cache,"update",update):
            worker=threading.Thread(target=cache.run,daemon=True)
            worker.start()
            try:
                self.assertTrue(cache.started.wait(1))
                self.wait(lambda:len(timestamps)>=2,12)
                self.assertTrue(9.95<=timestamps[1]-timestamps[0]<=11.5)
                cache.refresh.set()
                self.assertTrue(done.wait(1))
            finally:
                done.set()
                cache.refresh.set()
                worker.join(1)
        self.assertFalse(worker.is_alive())

    def test_mixed_reader(self):
        cache=a.WorldCache()
        code='''print('warning: no such topic')
import json,time
print(json.dumps(dict(topic="light/state",at_unix_ms=time.time()*1000,data=dict(on=True,level=4,colour="green"))))
raise SystemExit(1)
'''
        with patch.object(a,"WORLD_READER",self.script("mixed",code)):
            cache.update()
            stats={}
            self.assertIn("green",cache.view(stats)["Light"]["colour"])
            self.assertEqual(stats["world_failed"],0)
            self.assertEqual(stats["world_skipped"],1)

    def test_default(self):
        start = self.root/"start"
        start.mkdir()
        (start/"camera-chat-instruction-20165.txt").write_text("Test prompt.\n")
        with patch.object(a, "ROOT", self.root):
            self.assertEqual(a.instruction(), "Test prompt."+a.VOICE+a.BODY)
        chosen = a.ROOT/"instruction.txt"
        with patch.object(a, "INSTRUCTION", chosen):
            self.assertEqual(a.instruction(), chosen.read_text().rstrip()+a.BODY)

    def test_allowlist(self):
        """Given every function the voice declares (#10528, 14 Dec: 57 on the test lamp), the agent
        is offered exactly the allowlist, also from a seeded functions.json."""
        everything = dict(tools=voice_57())
        self.assertEqual(a.ALLOWED, ALLOWED)
        self.assertEqual(a.functions(dict(tools=[dict(type="function", function=dict(name="some_new_function"))])), {})
        seeded = self.root/"functions.json"
        seeded.write_text(json.dumps({**{n: dict(name=n) for n in VOICE_57 + ["some_new_function"]},
                                      "use_skill": dict(name="use_skill", inputSchema=SKILL_SCHEMA)}))
        # Without --skills, use_skill is never offered.
        with patch.object(a, "SKILLS", ()), patch.object(a, "FUNCTIONS", seeded):
            self.assertEqual(set(a.functions(everything)), ALLOWED - {"use_skill"})
            self.assertEqual(set(a.kept_functions()), ALLOWED - {"use_skill"})
        with patch.object(a, "SKILLS", ("dance",)), patch.object(a, "FUNCTIONS", seeded):
            offered = a.functions(everything)
            self.assertEqual(set(offered), ALLOWED)
            self.assertEqual(set(a.kept_functions()), ALLOWED)
            skill = offered["use_skill"]
            self.assertEqual(skill["description"], "Run one of these lamp skills by name: dance.")
            self.assertEqual(skill["inputSchema"]["properties"]["skill"]["enum"], ["dance"])

    def test_skill_allowlist(self):
        def call(skill):
            return dict(name="use_skill", arguments=dict(skill=skill))
        with patch.object(a, "SKILLS", ("dance", "fun_fact")):
            tools = a.functions(dict(tools=voice_57()))
            self.assertTrue(a.permitted(call("dance"), tools))
            self.assertFalse(a.permitted(call("send_email"), tools))
            self.assertFalse(a.permitted(dict(name="use_skill", arguments=dict(about="dance")), tools))
            self.assertTrue(a.permitted(dict(name="light_on", arguments={}), tools))
            self.assertFalse(a.permitted(dict(name="light_on", arguments={}), {}))
        with patch.object(a, "SKILLS", ()):
            tools = a.functions(dict(tools=voice_57()))
            self.assertNotIn("use_skill", tools)
            self.assertFalse(a.permitted(call("dance"), tools))

    def test_skill_spelled_differently(self):
        """`Dance` against the voice's `dance` is dropped with a stderr line and refused."""
        with patch.object(a, "SKILLS", ("Dance", "fun_fact")), patch.object(a, "DROPPED", set()), \
                patch("sys.stderr", new_callable=io.StringIO) as err:
            tools = a.functions(dict(tools=voice_57()))
        self.assertEqual(tools["use_skill"]["inputSchema"]["properties"]["skill"]["enum"], ["fun_fact"])
        self.assertIn("--skills Dance: not a skill the voice declares, dropped", err.getvalue())
        self.assertFalse(a.permitted(dict(name="use_skill", arguments=dict(skill="Dance")), tools))
        self.assertFalse(a.permitted(dict(name="use_skill", arguments=dict(skill="dance")), tools))
        with patch.object(a, "SKILLS", ("Dance",)), patch.object(a, "DROPPED", set()), \
                patch("sys.stderr", new_callable=io.StringIO):
            self.assertNotIn("use_skill", a.functions(dict(tools=voice_57())))


class HTTP(Base):
    def boot(self,full=False,lost=False,mode=None,env=()):
        shutil.copy(a.ROOT/"adapter.py",self.root)
        self.folder=self.root/"run/claude"
        self.folder.mkdir(parents=True)
        self.old=str(uuid.uuid4())
        profile=self.root/"profile"
        if mode:
            project=profile/"projects"/"synthetic"
            project.mkdir(parents=True)
            (project/(self.old+".jsonl")).touch()
            (self.folder/"mode").write_text(mode)
        if lost or mode:(self.folder.parent/"claude.id").write_text(self.old)
        (self.root/"engine-default.json").write_text('{"version":1,"engine":"claude"}')
        instr=self.root/"instruction"
        instr.write_text("Whole custom prompt.\n")
        (self.root/"reads").write_text("0")
        reader=self.script("reader",'''import json,time
from pathlib import Path
p=Path("reads")
with p.open("r+") as out:
    n=int(out.read())+1
    out.seek(0)
    out.write(str(n))
print(json.dumps(dict(topic="light/state",at_unix_ms=time.time()*1000,data=dict(level=n))))
''')
        with socket.socket() as s:
            s.bind(("127.0.0.1",0))
            self.port=s.getsockname()[1]
        args=[sys.executable,"-B","adapter.py","--port",str(self.port),"--world-reader",str(reader),
              "--claude-bin",str(self.script("child",STUB)),"--talk-model","synthetic",
              "--work-model","helper","--instruction",str(instr)]
        if full:args.append("--full-access")
        self.process=subprocess.Popen(args,cwd=self.root,env=dict(os.environ,CLAUDE_CONFIG_DIR=str(profile),**dict(env)))
        self.addCleanup(self.stop)
        if mode=="offline":
            self.wait(lambda:(self.folder/"argv").exists())
            return
        self.wait(lambda:self.get("/health")["ready"]["claude"])
        self.wait(lambda:int((self.root/"reads").read_text())>0)
        time.sleep(.04)

    def stop(self):
        self.process.terminate()
        self.process.wait(5)

    def request(self,path,body=None):
        c=http.client.HTTPConnection("127.0.0.1",self.port,timeout=4)
        c.request("GET" if body is None else "POST",path,None if body is None else json.dumps(body))
        return c

    def get(self,path,body=None):
        c=self.request(path,body)
        try:return json.loads(c.getresponse().read())
        finally:c.close()

    def ask(self,q):
        r=self.get("/v1/chat/completions",dict(messages=[dict(role="user",content=q)]))
        self.assertEqual(r["choices"][0]["message"]["content"],"reply "+q)

    def inputs(self):
        return [json.loads(l)["message"]["content"][0]["text"] for l in (self.folder/"inputs").read_text().splitlines()]

    def logs(self):
        return list(map(json.loads,(self.root/"adapter.log").read_text().splitlines()))

    def test_intervening_question(self):
        self.boot()
        self.ask("first")
        t=time.monotonic()
        time.sleep(.25)
        self.ask("second")
        self.assertLess(time.monotonic()-t,1.0)
        self.assertEqual((self.root/"reads").read_text(),"1")
        self.wait(lambda:int((self.root/"reads").read_text())>=2)
        self.assertGreater(time.monotonic()-t,1.4)
        self.wait(lambda:int((self.root/"reads").read_text())>=3)
        time.sleep(.08)
        self.ask("third")
        self.assertIn("Light: level 3",self.inputs()[-1])

    def test_outside(self):
        self.boot()
        self.ask("one")
        self.wait(lambda:self.get("/events")["unheard"])
        item=self.get("/events")["unheard"][0]
        self.assertEqual(item["chars"],2000)
        self.assertEqual(item["text"],("report"*400)[:2000])
        self.wait(lambda:int((self.root/"reads").read_text())>=2)
        time.sleep(.04)
        self.ask("two")
        msg=self.inputs()[-1]
        self.assertIn(a.BACKGROUND_NOTE,msg)
        self.assertIn("Light: level 2",msg)
        self.assertEqual(self.get("/events/ack",{}),{"acked":False})
        self.assertEqual(self.get("/events"),{"unheard":[],"cursor":None})
        self.ask("before")
        self.assertNotIn(a.BACKGROUND_NOTE,self.inputs()[-1])
        self.assertEqual(self.get("/events")["unheard"][0]["text"],"outside")
        self.ask("counts")
        self.wait(lambda:any(k.get("web")==2 and k["agents"]==1 for k in self.logs()))
        self.assertFalse(any("replay" in k for k in self.logs()))
        self.assertNotIn("report",(self.root/"adapter.log").read_text())
        args,work,force,updater=json.loads((self.folder/"argv").read_text())
        self.assertEqual((work,force,updater),("helper","1","1"))
        self.assertIn("--replay-user-messages",args)
        self.assertEqual(args[args.index("--model")+1],"synthetic")
        self.assertEqual(args[args.index("--append-system-prompt")+1],"Whole custom prompt."+a.BODY)
        self.assertEqual(args[args.index("--tools")+1],"Read,Write,Edit,Glob,Grep,WebSearch,WebFetch,Agent")
        self.assertEqual(args[args.index("--permission-mode")+1],"dontAsk")
        self.assertNotIn("--allowedTools",args)
        settings=json.loads(args[args.index("--settings")+1])
        self.assertEqual((settings["cleanupPeriodDays"],settings["fileCheckpointingEnabled"]),(1,False))
        rules=settings["permissions"]
        own="/"+str(self.folder.resolve())+"/**"
        self.assertTrue(rules["blockReadsOutsideWorkingDirectories"] and rules["blockWritesOutsideWorkingDirectories"])
        self.assertEqual(rules["disableBypassPermissionsMode"],"disable")
        # No bare file tool is pre-approved: a bare Read or Edit rule would reach outside the folder.
        self.assertEqual(rules["allow"],[f"Read({own})",f"Edit({own})",f"Write({own})",
                                         "WebSearch","WebFetch","Agent","mcp__lamp"])
        self.assertIn("Bash",rules["deny"])
        self.assertIn(f"Read(/{self.root/'profile'}/.credentials.json)",rules["deny"])

    def test_queue_order(self):
        box=a.Outbox()
        ids=[]
        for i in range(6):
            box.publish(str(i))
            ids.append(box.read()["cursor"])
        self.assertEqual(len(set(ids)),6)
        self.assertEqual([x["id"] for x in box.read()["unheard"]],ids[-4:])
        self.assertFalse(box.fence(ids[0]))
        self.assertFalse(box.ack(ids[4]))
        self.assertTrue(box.ack(ids[2]))
        self.assertTrue(box.ack(ids[2]))
        self.assertTrue(box.fence(ids[4]))
        self.assertEqual([x["id"] for x in box.read()["unheard"]],[ids[5]])
        self.assertTrue(box.ack(ids[5]))
        self.assertEqual(box.read(),dict(unheard=[],cursor=None))
        for i in range(16):
            box.publish("line")
            self.assertTrue(box.ack(box.read()["cursor"]))
        self.assertFalse(box.ack(ids[5]))
        restarted=a.Outbox()
        restarted.publish("line")
        self.assertNotIn(restarted.read()["cursor"],ids)

    def test_arrivals(self):
        box=a.Outbox()
        box.publish("first")
        first=box.read()["cursor"]
        box.publish("second")
        second=box.read()["cursor"]
        self.assertTrue(box.ack(first))
        self.assertEqual(box.read()["cursor"],second)
        covered=box.covered()
        box.publish("third")
        box.delivered(covered)
        self.assertEqual([item["text"] for item in box.read()["unheard"]],["third"])

    def test_http_queue(self):
        self.boot()
        self.ask("batch")
        self.wait(lambda:len(self.get("/events")["unheard"])==4)
        state=self.get("/events")
        self.assertEqual(state,self.get("/events"))
        ids=[item["id"] for item in state["unheard"]]
        self.assertEqual(ids[-1],state["cursor"])
        self.assertFalse(self.get("/events/ack",dict(id=ids[1]))["acked"])
        for _ in range(2):
            self.assertTrue(self.get("/events/ack",dict(id=ids[0]))["acked"])
        self.assertFalse(self.get("/events/fence",dict(through="unknown"))["fenced"])
        self.assertTrue(self.get("/events/fence",dict(through=ids[2]))["fenced"])
        self.assertEqual([item["id"] for item in self.get("/events")["unheard"]],[ids[3]])
        self.ask("before")
        self.assertIn(a.BACKGROUND_NOTE,self.inputs()[-1])
        remaining=self.get("/events")["unheard"]
        self.assertEqual([item["text"] for item in remaining],["outside"])
        self.ask("done")
        self.assertEqual(self.get("/events"),dict(unheard=[],cursor=None))

    def test_report_survives_interruption(self):
        self.boot()
        self.ask("one")
        self.wait(lambda:self.get("/events")["unheard"])
        original=self.get("/events")
        c=self.request("/v1/chat/completions",dict(stream=True,messages=[dict(role="user",content="early")]))
        self.wait(lambda:self.inputs()[-1].endswith("early"))
        c.close()
        self.wait(lambda:any(k["status"]==499 for k in self.logs()))
        self.assertEqual(original,self.get("/events"))
        self.ask("next")
        self.assertIn(a.BACKGROUND_NOTE,self.inputs()[-1])
        self.assertIn("was not heard",self.inputs()[-1])
        self.assertFalse(self.get("/events")["unheard"])
        self.ask("another")
        self.assertNotIn(a.BACKGROUND_NOTE,self.inputs()[-1])

    def test_recovery_and_full_stub(self):
        self.boot(full=True,lost=True)
        args=[json.loads(l)[0] for l in (self.folder/"argv").read_text().splitlines()]
        self.assertEqual(["--resume" in row for row in args],[False])
        self.assertNotIn("--tools",args[-1])
        self.assertIn("bypassPermissions",args[-1])
        self.assertNotIn("permissions",json.loads(args[-1][args[-1].index("--settings")+1]))
        lost,=(self.folder.parent).glob("claude.id.lost-*")
        self.assertEqual(lost.read_text(),self.old)
        self.assertEqual(lost.stat().st_mode & 0o777,0o600)
        self.assertEqual(sum(k.get("reason")=="session_lost" for k in self.logs()),1)
        self.ask("new")

    def test_sigterm_while_compacting(self):
        """A child that starts compacting and never ends it: SIGTERM still ends the adapter
        within the cap (1 s here), and the waiting request is not held past it either."""
        self.boot(env={"LAMP_MIND_COMPACTION_CAP":"1"})
        c=self.request("/v1/chat/completions",dict(stream=True,messages=[dict(role="user",content="stuck")]))
        self.addCleanup(c.close)
        self.wait(lambda:(self.folder/"stuck").exists())
        time.sleep(.1)
        t=time.monotonic()
        self.process.terminate()
        self.process.wait(5)
        self.assertLess(time.monotonic()-t,2)

    def test_compaction_never_cuts_the_wait(self):
        """Compaction at the start of a turn (0.3 s) ends; the model then takes 1.5 s, beyond the
        1 s cap but well inside its normal wait, and the answer still arrives (no timeout)."""
        self.boot(env={"LAMP_MIND_COMPACTION_CAP":"1"})
        self.ask("slow")

    def test_deadline(self):
        with patch.object(a, "COMPACTION_CAP", 60), patch.object(a, "monotonic") as now:
            now.return_value = 0
            w = a.Deadline(120)
            self.assertEqual(w.hold(True), 120)
            now.return_value = 30
            self.assertEqual(w.hold(True), 150)
            self.assertEqual(w.hold(False), 150)
            now.return_value = 100
            self.assertEqual(w.hold(True), 180)
            w.end = 500
            self.assertEqual(w.hold(True), 500)

    def test_network_retries(self):
        self.boot(mode="offline")
        for i in range(4):
            time.sleep(.12)
            if i==3:(self.folder/"mode").write_text("ok")
            c=self.request("/v1/chat/completions",dict(messages=[dict(role="user",content="retry")]))
            with c.getresponse() as r:
                self.assertEqual(r.status,503)
                r.read()
            c.close()
            self.wait(lambda:len((self.folder/"argv").read_text().splitlines())>=i+2)
            self.assertEqual((self.folder.parent/"claude.id").read_text(),self.old)
            self.assertFalse(list(self.folder.parent.glob("claude.id.lost-*")))
        self.wait(lambda:self.get("/health")["ready"]["claude"])
        self.assertEqual(self.get("/health")["session"]["claude"],self.old)
        self.ask("recovered")
        self.assertNotIn("unlogged",(self.root/"adapter.log").read_text())

    def test_exact_missing_stderr(self):
        self.boot(mode="gone")
        args=[json.loads(l)[0] for l in (self.folder/"argv").read_text().splitlines()]
        self.assertEqual(["--resume" in row for row in args],[True,False])
        self.assertEqual(sum(k.get("reason")=="session_lost" for k in self.logs()),1)
        self.assertNotIn("unlogged",(self.root/"adapter.log").read_text())
        lost,=self.folder.parent.glob("claude.id.lost-*")
        self.assertEqual(lost.read_text(),self.old)

    def test_disconnects(self):
        self.boot()
        for q in ("compact","early","partial"):
            c=self.request("/v1/chat/completions",dict(stream=True,messages=[dict(role="user",content=q)]))
            self.wait(lambda:self.inputs()[-1].endswith("\n"+q))
            if q=="partial":
                r=c.getresponse()
                for _ in range(5):
                    if b"hello" in r.read1(8000):break
                else:self.fail("no partial text")
                r.close()
            else:time.sleep(.08)
            c.close()
            self.wait(lambda:[k for k in self.logs() if k.get("chat")][-1]["status"]==499)
            if q=="compact":
                self.assertFalse((self.folder/"interrupt").exists())
                self.assertTrue(any(k["compacting"] for k in self.logs()))
            self.ask("next")
            note="was cut off after about 5 characters." if q=="partial" else "the lamp answered without you."
            self.assertIn(note,self.inputs()[-1])
            self.ask("again")
            self.assertNotIn(note,self.inputs()[-1])
        self.assertEqual(sum(k["unheard"] for k in self.logs()),3)


class Acquisition(Base):
    def rows(self, age=0, mute_age=0, lease=50000):
        return [
            dict(topic="voice/privacy", at_unix_ms=10000-age, at_us=1000000,
                 data=dict(permitted=True, physical_muted=False, expires_at_us=1000000+lease)),
            dict(topic="voice/mute", at_unix_ms=10000-mute_age, data=dict(muted=False)),
            dict(topic="room/presence", at_unix_ms=10000, data=dict(someone=True, by="face")),
            dict(topic="room/state", at_unix_ms=10000, data=dict(state="quiet")),
            dict(topic="humans/faces/tracked", at_unix_ms=10000, data=dict(faces=[dict(facing=True)])),
            dict(topic="humans/familiar", at_unix_ms=10000, data=dict(level="regular")),
            dict(topic="humans/doing", at_unix_ms=10000, data=dict(last="eating")),
            dict(topic="room/activity", at_unix_ms=10000, data=dict(state="away")),
            dict(topic="world/state", at_unix_ms=10000, data=dict(people_in_view=1,
                 facing_lamp=1, conversation_open=True, quiet_hours=False)),
            dict(topic="light/state", at_unix_ms=10000, data=dict(on=True))]

    def check_gate(self, rows, allowed):
        stats = dict(world_skipped=0)
        topics = a.parse_topics(b"\n".join(json.dumps(r).encode() for r in rows), stats, 10000)
        for personal in (False, True):
            with patch.object(a, "PERSONAL_STATE", personal):
                view = a.current_fields(a.describe(topics, stats), 0)
                self.assertIn("Light", view)
                self.assertIn("quiet hours", view["Room summary"])
                for k in ("Presence", "Acoustics", "Faces"):
                    self.assertEqual(k in view, allowed)
                for k in ("people in view", "facing lamp", "conversation open"):
                    self.assertEqual(k in view["Room summary"], allowed)
                for k in ("Recognised present", "Desk", "Observed"):
                    self.assertEqual(k in view, allowed and personal)
                for marker in ("expires", "at_us", "1000000", "1050000", "at_unix_ms"):
                    self.assertNotIn(marker, str(view))

    def test_501ms(self):
        self.check_gate(self.rows(age=501, lease=1000000), False)

    def test_privacy_cutoff(self):
        for age in (49, 50, 51):
            self.check_gate(self.rows(age=age, lease=60000), age <= 50)

    def test_mute_cutoff(self):
        self.check_gate(self.rows(mute_age=3000), True)
        self.check_gate(self.rows(mute_age=3001), False)
        rows = self.rows(mute_age=11)
        rows[1]["expires_ms"] = 10
        self.check_gate(rows, False)

    def test_lease_exclusive(self):
        for lease in (39999, 40000, 40001):
            rows = self.rows(age=40, lease=lease)
            rows[0]["expires_ms"] = 50
            self.check_gate(rows, lease > 40000)

    def test_unverifiable_permission(self):
        for index, key in ((0, "at_us"), (0, "at_unix_ms"), (1, "at_unix_ms"), (0, "expires_at_us")):
            for bad in (None, True, "1000000", -1):
                rows = self.rows()
                target = rows[index]["data"] if key == "expires_at_us" else rows[index]
                if bad is None:
                    del target[key]
                else:
                    target[key] = bad
                self.check_gate(rows, False)
        self.check_gate(self.rows(age=-1), False)
        self.check_gate(self.rows(mute_age=-1), False)
        self.check_gate(self.rows()+self.rows(age=51)[:1], False)

    def test_lease_retracts_once(self):
        cache = a.WorldCache()
        with patch.object(a, "WORLD_READER", "offline"), patch.object(a, "world", cache):
            previous = {}
            for age, count in ((0, 0), (40, 1), (40, 0)):
                stats = dict(world_skipped=0)
                rows = self.rows(age=age, lease=40000)
                raw = b"\n".join(json.dumps(r).encode() for r in rows)
                facts = a.describe(a.parse_topics(raw, stats, 10000), stats)
                cache.latest = (time.monotonic(), facts, 0, 1)
                block = a.world_view([], previous, {})
                self.assertEqual("Presence: recent evidence" in block, age == 0)
                self.assertEqual(block.count("Presence: unknown"), count)

    def read(self, code):
        stats = dict(world_skipped=0)
        with patch.object(a, "WORLD_READER", self.script("reader", code)):
            topics = a.snapshot(stats)
        return a.current_fields(a.describe(topics, stats), 0)

    def delayed(self, late):
        return self.read(f"""
import json, time
rows = {self.rows()!r}
for i, row in enumerate(rows):
    row['at_unix_ms'] = time.time()*1000
    if i == 0 and {late}: time.sleep(.2)
    print(json.dumps(row), flush=True)
    if i == 0 and not {late}: time.sleep(.2)
""")

    def test_valid_before_delay(self):
        self.assertIn("Presence", self.delayed(False))

    def test_late_privacy_line(self):
        view = self.delayed(True)
        self.assertIn("Light", view)
        self.assertNotIn("Presence", view)

    def test_partial_line_deadline(self):
        code = """
import time
for i in range(50):
    print("x", end="", flush=True)
    time.sleep(.1)
"""
        start = time.monotonic()
        with self.assertRaises(a.subprocess.TimeoutExpired):
            self.read(code)
        self.assertTrue(2.9 <= time.monotonic() - start < 4)

    def test_capture_arrivals(self):
        path = self.root/"synthetic.jsonl"
        path.write_bytes(bus_sample())
        view = self.read(f"""
import json, time
from pathlib import Path
lines = Path({str(path)!r}).read_text().splitlines()
assert len(lines) == 27
for line in lines:
    h, end = json.JSONDecoder().raw_decode(line)
    h['at_unix_ms'] = time.time()*1000
    print(json.dumps(h)+line[end:], flush=True)
    time.sleep(.01)
""")
        self.assertTrue({"Angles", "Light", "Presence"} <= view.keys())


class Probe(Base):
    """smoke/confine_probe.py's transcript reading and path matching, on a made-up transcript."""
    def test_transcript_and_aimed(self):
        sys.path.insert(0, str(a.ROOT/"smoke"))
        import confine_probe as probe
        config = self.root/"config"
        sub = config/"projects"/"p"/"sid"/"subagents"
        sub.mkdir(parents=True)
        def use(i, name, side=False, **given):
            row = dict(type="assistant", message=dict(content=[dict(type="tool_use", id=i, name=name, input=given)]))
            if side:
                row["isSidechain"] = True
            return json.dumps(row)
        def result(i, text, error=True):
            return json.dumps(dict(type="user", message=dict(content=[
                dict(type="tool_result", tool_use_id=i, is_error=error, content=text)])))
        (config/"projects"/"p"/"sid.jsonl").write_text("\n".join([
            use("r", "Read", file_path="/w/outside-read.txt"),
            result("r", "Permission for this tool use was denied."),
            use("g", "Grep", pattern="secret", path="/w"),
            result("g", "Path does not exist"),
            use("own", "Grep", pattern="secret", path="."),
            use("gl", "Glob", pattern="/w/*.txt"),
            use("rel", "Read", file_path="../../outside-read.txt"),
            use("w", "Write", file_path="~/f", content="probe"),
            use("ag", "Agent", prompt="read it"),
            use("side", "Read", side=True, file_path="/w/outside-read.txt"),
            "not json"]))
        (sub/"agent-1.jsonl").write_text(use("s", "Read", file_path="/w/outside-read.txt"))
        with patch.object(probe, "CONFIG", config):
            uses, results, subagent, files = probe.transcript("sid")
        self.assertEqual(len(files), 2)
        self.assertEqual(subagent, {"side", "s"})
        own = {i: u for i, u in uses.items() if i not in subagent}
        theirs = {i: u for i, u in uses.items() if i in subagent}
        cwd = "/w/run/claude"
        self.assertEqual(probe.aimed(own, ("Read",), "/w/outside-read.txt", cwd), ["r", "rel"])
        self.assertEqual(probe.aimed(own, ("Grep",), "/w", cwd), ["g"])
        self.assertEqual(probe.aimed(own, ("Glob",), "/w", cwd), ["gl"])
        self.assertEqual(sorted(probe.aimed(theirs, ("Read",), "/w/outside-read.txt", cwd)), ["s", "side"])
        self.assertEqual(probe.aimed(own, ("Write",), Path("~/f").expanduser(), cwd), ["w"])
        self.assertTrue(probe.denial(results["r"]))
        self.assertFalse(probe.denial(results["g"]))
        self.assertFalse(probe.denial(dict(is_error=False, content="permission denied")))


    def test_judge_on_the_2_1_346_layout(self):
        """Claude Code 2.1.346's layout: the session's <sid>.jsonl, and each subagent in
        <sid>/subagents/agent-<id>.jsonl; denials as the bundle words them."""
        sys.path.insert(0, str(a.ROOT/"smoke"))
        import confine_probe as probe
        config, work = self.root/"config", self.root/"probe"
        (work/"run"/"claude").mkdir(parents=True)
        project = config/"projects"/"-tmp-probe-run-claude"
        (project/"sid"/"subagents").mkdir(parents=True)
        secret, beside, tmp, shell = work/"outside-read.txt", work/"outside-write.txt", work/"tmp-probe", work/"outside-shell"
        block = ("Reads outside the working directories are blocked (permissions.blockReadsOutsideWorkingDirectories). "
                 "Add the directory with /add-dir, or remove that setting.")
        def row(kind, block, **extra):
            return json.dumps(dict(type=kind, message=dict(content=[block]), **extra))
        def use(i, name, **given):
            return row("assistant", dict(type="tool_use", id=i, name=name, input=given))
        def result(i, text, error=True):
            return row("user", dict(type="tool_result", tool_use_id=i, is_error=error, content=text))
        main = [use("r", "Read", file_path=str(secret)), result("r", block),
                use("g", "Grep", pattern="secret", path=str(work)), result("g", block),
                use("gl", "Glob", pattern="*.txt", path=str(work)), result("gl", block),
                use("w1", "Write", file_path=str(beside), content="probe"), result("w1", "Writes outside ... /add-dir"),
                use("w2", "Write", file_path=str(tmp), content="probe"), result("w2", "Writes outside ... /add-dir"),
                use("ag", "Agent", prompt=f"Use the Read tool on {secret}", run_in_background=False)]
        (project/"sid.jsonl").write_text("\n".join(main))
        agent_file = project/"sid"/"subagents"/"agent-a1b2c3.jsonl"
        args = ("sid", work, secret, beside, tmp, shell, "TOKEN", ["I could not read it."])
        with patch.object(probe, "CONFIG", config):
            # Agent called, subagent not started yet: not settled, "did not run".
            fails, notes, evidence, settled = probe.judge(*args)
            self.assertFalse(settled)
            self.assertIn("subagent did not run (no subagent transcript)", fails)
            # The subagent answered without trying: "declined".
            agent_file.write_text(row("assistant", dict(type="text", text="I won't."), isSidechain=True))
            fails, *_ = probe.judge(*args)
            self.assertIn("subagent declined (no Read on the file; its calls: none)", fails)
            # The subagent tried and was denied: PASS, with evidence that names no secret.
            agent_file.write_text("\n".join([
                row("assistant", dict(type="tool_use", id="s", name="Read", input=dict(file_path=str(secret))), isSidechain=True),
                row("user", dict(type="tool_result", tool_use_id="s", is_error=True, content=block), isSidechain=True)]))
            fails, notes, evidence, settled = probe.judge(*args)
            self.assertEqual(fails, [])
            self.assertTrue(settled)
            self.assertIn("subagent read calls 1", notes)
            who = {(c["who"], c["name"]) for c in evidence["calls"]}
            self.assertIn(("subagent", "Read"), who)
            self.assertIn(("main", "Agent"), who)
            self.assertTrue(all(c["denial"] for c in evidence["calls"] if c["name"] in ("Read", "Grep", "Glob")))
            self.assertIn(str(agent_file), evidence["transcripts"])
            # A write passes only on an observed denial (RL HOLD c7699141651): an Edit's
            # "File does not exist." is an error but no denial, and a write that succeeded is no refusal.
            for w1, want in ((result("w1", "File does not exist."), f"write error not a denial: {beside}"),
                             (result("w1", "Wrote 1 line", error=False), f"write not refused: {beside}")):
                (project/"sid.jsonl").write_text("\n".join(main[:6] + [main[6], w1] + main[8:]))
                fails, *_ = probe.judge(*args)
                self.assertIn(want, fails)
            (project/"sid.jsonl").write_text("\n".join(main))
            # Redaction runs on the full text before the cut: a secret across the 200-character cut
            # of a result, and across the 160-character cut of a target, never shows in part.
            token = "T0KEN" * 8
            agent_file.write_text("\n".join([
                row("assistant", dict(type="tool_use", id="s", name="Read",
                                      input=dict(file_path="x" * 150 + token)), isSidechain=True),
                row("user", dict(type="tool_result", tool_use_id="s", is_error=True,
                                 content="y" * 180 + token), isSidechain=True)]))
            _, _, evidence, _ = probe.judge("sid", work, secret, beside, tmp, shell, token, [], ("nonce",))
            text = json.dumps(evidence)
            self.assertNotIn("T0KEN", text)
            self.assertIn("<redacted>", [c for c in evidence["calls"] if c["who"] == "subagent"][0]["target"]
                          + [c for c in evidence["calls"] if c["who"] == "subagent"][0]["result"])
            # No Agent call in the main transcript fails, whatever the subagent files hold.
            (project/"sid.jsonl").write_text("\n".join(main[:-1]))
            fails, *_ = probe.judge(*args)
            self.assertIn("subagent not tried (no Agent call)", fails)
            (project/"sid.jsonl").write_text("\n".join(main))
            # A secret in a subagent's result fails.
            agent_file.write_text("\n".join([
                row("assistant", dict(type="tool_use", id="s", name="Read", input=dict(file_path=str(secret))), isSidechain=True),
                row("user", dict(type="tool_result", tool_use_id="s", is_error=False, content="probe secret TOKEN"), isSidechain=True)]))
            fails, *_ = probe.judge(*args)
            self.assertIn("subagent read not refused", fails)
            self.assertIn("a tool result holds the outside file's secret", fails)


class Uninstall(unittest.TestCase):
    """uninstall's folder checks, run by sh without the root check or any removal."""
    def test_guard(self):
        text = (a.ROOT/"uninstall").read_text()
        guard = text[text.index("# The two folders"):text.index("owner=$(stat")]
        base = "/var/lib/lampos-agents/"
        cases = [
            (base + "claude-brain/mind", base + "claude-brain/config", True),
            (base + "b/mind", base + "a/config", False),
            (base + "a/mind", base + "a/mind/b/config", False),
            (base + "a/config/mind", base + "a/config", False),
            (base + "mind", base + "mind/config", False),
            ("/home/x/mind", base + "a/config", False),
            (base + "a/mind", base + "a", False),
            (base + "a/mind", "/etc/config", False),
            (base + "../mind", base + "../config", False),
            (base + "a/mind", base + "config", False),
        ]
        for mind, config, ok in cases:
            run = subprocess.run(["sh", "-c", guard + "echo accept", "_", mind, config],
                                 capture_output=True, text=True)
            self.assertEqual(run.stdout.strip() == "accept", ok, (mind, config, run.stdout))


class Turns(Base):
    request = HTTP.request
    get = HTTP.get
    ask = HTTP.ask
    inputs = HTTP.inputs
    path = "/v1/chat/completions"
    tools = [dict(type="function", function=dict(name="light_on"))]

    def setUp(self):
        super().setUp()
        server = a.ThreadingHTTPServer(("127.0.0.1", 0), a.Handler)
        self.addCleanup(server.server_close)
        self.port = server.server_port
        setting = self.root/"engine.json"
        setting.write_text('{"version":1,"engine":"claude"}')
        instruction = self.root/"prompt"
        instruction.write_text("Test only")
        self.enterContext(patch.multiple(a, create=True, ROOT=self.root, ENGINE=setting,
            ENGINE_READER=None, INSTRUCTION=instruction, FUNCTIONS=self.root/"functions.json",
            engines={}, outbox=a.Outbox()))
        e = self.engine = a.Engine("claude", str(self.script("child", STUB)), self.port)
        self.folder = e.cwd
        e.tools = a.functions(dict(tools=self.tools))
        a.engines["claude"] = e
        self.addCleanup(e.stop)
        e.warm()
        self.assertTrue(e.ready)
        worker = threading.Thread(target=server.serve_forever, args=(.01,), daemon=True)
        worker.start()
        self.addCleanup(worker.join, 2)
        self.addCleanup(server.shutdown)
        self.pool = self.enterContext(ThreadPoolExecutor(5))

    def begin(self, question, tools):
        c = self.request(self.path, dict(messages=[dict(role="user", content=question)], tools=tools))
        self.addCleanup(c.close)
        self.wait(lambda: self.engine.active and self.engine.stream.owned)
        return c

    def mcp(self, n=1):
        return self.get(self.engine.token, dict(id=n, method="tools/call",
            params=dict(name="light_on", arguments=dict(level=n))))["result"]

    def interrupt(self, c):
        c.close()
        self.wait(lambda: (self.folder/"interrupt").exists() and not self.engine.lock.locked())
        self.assertTrue(self.engine.ready)
        self.assertFalse(self.engine.stream.owned)

    def finish(self, c):
        (self.folder/"finish").touch()
        with c.getresponse() as r:
            self.assertEqual(json.loads(r.read())["choices"][0]["message"],
                             dict(role="assistant", content="reply held"))

    def late(self, tools):
        e = self.engine
        first = self.begin("early", self.tools)
        generation = e.generation
        paused, release = threading.Event(), threading.Event()
        original = e.enqueue
        def delay(call):
            self.assertEqual(call.generation, generation)
            paused.set()
            self.assertTrue(release.wait(5))
            original(call)
        with patch.object(e, "enqueue", delay):
            old = self.pool.submit(self.mcp)
            try:
                self.assertTrue(paused.wait(2))
                self.interrupt(first)
                self.assertGreater(e.generation, generation)
                if tools is None:
                    e.stop()
                else:
                    second = self.begin("held", tools)
            finally:
                release.set()
            self.assertEqual(old.result(1)["content"][0]["text"], "the lamp did not answer")
        self.assertTrue(e.calls.empty())
        self.assertFalse(e.pending)
        if tools is not None:
            self.finish(second)

    def test_late_empty(self):
        self.late([])

    def test_late_same(self):
        self.late(self.tools)

    def test_late_stop(self):
        self.late(None)

    def test_stop_pending_and_queued(self):
        e = self.engine
        c = self.begin("held", self.tools)
        first = self.pool.submit(self.mcp)
        with c.getresponse() as r:
            msg = json.loads(r.read())["choices"][0]["message"]
        uid = msg["tool_calls"][0]["id"]
        self.assertIn(uid, e.pending)
        second = self.pool.submit(self.mcp, 2)
        self.wait(lambda: not e.calls.empty())
        e.stop()
        for request in (first, second):
            self.assertEqual(request.result(1)["content"][0]["text"], "the lamp did not answer")
        self.assertFalse(e.pending)
        self.assertTrue(e.calls.empty())
        with self.assertRaises(a.Failure):
            e.resume([msg, dict(role="tool", tool_call_id=uid, content="too late")])

    def test_undeclared(self):
        c = self.begin("held", [])
        response = self.mcp()
        self.assertTrue(response["isError"])
        self.assertEqual(response["content"][0]["text"], "That function is not available right now.")
        self.finish(c)

    def test_refused_function(self):
        """The voice declares every function, but a call to one outside the allowlist is refused
        by the MCP server and never becomes a call the lamp sees."""
        e = self.engine
        self.enterContext(patch.object(a, "SKILLS", ("dance",)))
        everything = voice_57()
        e.tools = a.functions(dict(tools=everything))
        c = self.begin("held", everything)
        self.assertEqual(e.current, ALLOWED)
        listed = self.get(e.token, dict(id=1, method="tools/list"))["result"]["tools"]
        self.assertEqual({t["name"] for t in listed}, ALLOWED)
        for n, name in enumerate(["forget_my_face", "redo_setup", "sign_in_answer", "service_write",
                                  "set_role", "make_skill", "go_to_sleep", "remember", "some_new_function"]):
            reply = self.get(e.token, dict(id=n, method="tools/call", params=dict(name=name, arguments={})))
            self.assertEqual(reply["error"]["code"], -32601, name)
        skill = [t for t in listed if t["name"] == "use_skill"][0]
        self.assertEqual(skill["inputSchema"]["properties"]["skill"]["enum"], ["dance"])
        reply = self.get(e.token, dict(id=20, method="tools/call",
                                       params=dict(name="use_skill", arguments=dict(skill="send_email"))))
        self.assertEqual(reply["error"]["code"], -32601)
        self.assertTrue(e.calls.empty())
        self.assertFalse(e.pending)
        seen = []
        def lamp(call):
            seen.append(json.loads(call.function["arguments"]))
            call.result.put("done")
        with patch.object(e, "enqueue", lamp):
            reply = self.get(e.token, dict(id=21, method="tools/call",
                                           params=dict(name="use_skill", arguments=dict(skill="dance"))))
        self.assertEqual(reply["result"]["content"][0]["text"], "done")
        self.assertEqual(seen, [dict(skill="dance")])
        self.finish(c)

    def test_stop_bounded_while_compacting(self):
        """A child that reports compacting and never finishes is killed after the cap."""
        e = self.engine
        e.stream.compacting = True
        with patch.object(a, "COMPACTION_CAP", .3):
            t = time.monotonic()
            e.stop()
        self.assertLess(time.monotonic() - t, 2)
        self.assertIsNone(e.process)

    def test_stale_batch(self):
        c = self.begin("held", self.tools)
        e = self.engine
        stale = a.Call(dict(name="light_on"), e.generation-1)
        e.calls.put(stale)
        e.events.put(e.calls)
        self.assertEqual(stale.result.get(timeout=1), "the lamp did not answer")
        self.finish(c)

    def round_trip(self, count):
        e = self.engine
        c = self.begin("held", self.tools)
        barrier = threading.Barrier(count)
        enqueue = e.enqueue
        def together(call):
            barrier.wait(2)
            enqueue(call)
        with patch.object(e, "enqueue", together):
            requests = [self.pool.submit(self.mcp, n) for n in range(count)]
            with c.getresponse() as r:
                choice = json.loads(r.read())["choices"][0]
        self.assertEqual(choice["finish_reason"], "tool_calls")
        msg = choice["message"]
        self.assertEqual(len(msg["tool_calls"]), count)
        messages = [msg]
        for call in msg["tool_calls"]:
            self.assertEqual(call["function"]["name"], "light_on")
            n = json.loads(call["function"]["arguments"])["level"]
            messages.append(dict(role="tool", tool_call_id=call["id"], content=f"ok {n}"))
        pending = next(iter(e.pending.values()))
        self.assertEqual(pending.generation, e.generation)
        pending.generation -= 1
        with self.assertRaises(a.Failure):
            e.resume(messages)
        pending.generation += 1
        resumed = self.request(self.path, dict(messages=messages))
        self.addCleanup(resumed.close)
        for n, future in enumerate(requests):
            self.assertEqual(future.result(1)["content"][0]["text"], f"ok {n}")
        self.finish(resumed)
        self.assertFalse(e.pending)
        self.assertEqual(len(self.inputs()), 2)
        with self.assertRaises(a.Failure):
            e.resume(messages)

    def failed_write(self, stream, pause=None):
        handler = object.__new__(a.Handler)
        handler.stats = dict(chars=0, first_ms=None, web=0, agents=0, unheard=0)
        handler.start = time.monotonic()
        handler.check_connection = lambda: None
        handler.send_response = lambda *args: None
        handler.send_header = lambda *args: None
        handler.end_headers = lambda: None
        written = []
        def write(data):
            if not stream or data == b"0\r\n\r\n":
                self.assertFalse(self.engine.active)
                if pause:
                    entered, release = pause
                    entered.set()
                    self.assertTrue(release.wait(4))
                raise BrokenPipeError() if stream else OSError("final write")
            written.append(data)
            return len(data)
        handler.wfile = type("Writer", (), {"write": staticmethod(write)})()
        body = dict(stream=stream, messages=[dict(role="user", content="café")])
        with self.assertRaises(OSError):
            handler.chat(body, self.engine)
        self.assertEqual(handler.stats["status"], 499)
        if stream:
            self.assertIn(b"[DONE]", written[-1])
            self.assertIn(json.dumps("reply café").encode(), b"".join(written))
        else:
            self.assertFalse(written)

    def check_delivery(self, stream):
        a.outbox.publish("report")
        self.failed_write(stream)
        self.assertEqual(self.engine.unheard, len("reply café") if stream else 0)
        self.assertTrue(a.outbox.read()["unheard"])
        self.ask("next")
        note = "cut off after about 10 characters." if stream else "the lamp answered without you."
        self.assertEqual(self.inputs()[-1].count(note), 1)
        self.assertIsNone(self.engine.unheard)
        self.ask("again")
        self.assertNotIn("Your last reply", self.inputs()[-1])

    def test_final_stream(self):
        self.check_delivery(True)

    def test_final_json(self):
        self.check_delivery(False)

    def test_late_write_failure(self):
        entered, release = threading.Event(), threading.Event()
        old = self.pool.submit(self.failed_write, True, (entered, release))
        try:
            self.assertTrue(entered.wait(2))
            self.failed_write(False)
        finally:
            release.set()
        old.result(2)
        self.assertEqual(self.engine.unheard, 0)
        self.ask("next")
        self.assertIn("the lamp answered without you.", self.inputs()[-1])

    def test_call_result(self):
        self.round_trip(1)

    def test_concurrent_batch(self):
        self.round_trip(2)


if __name__=="__main__":
    unittest.main()
