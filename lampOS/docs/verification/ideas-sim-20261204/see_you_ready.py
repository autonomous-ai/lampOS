import lamp, runpy
original=lamp.listen
def listen(*args,**kwargs):
    result=original(*args,**kwargs)
    print('subscribed',flush=True)
    return result
lamp.listen=listen
runpy.run_path('/Users/autonomous/harnesses/worktrees/autonomous-os/brave-fjord/.harness/kit-ideas-sim/lampOS/dev/showcase/see-you/main.py',run_name='__main__')
