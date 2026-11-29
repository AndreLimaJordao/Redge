import json
from System.Threading import Monitor
from Antmicro.Renode.Core import EmulationManager
from Antmicro.Renode.Peripherals.UART import IUART

_redge_gate = System.Object()
_redge_events = []
_redge_lost = 0

def _redge_time():
    return EmulationManager.Instance.CurrentEmulation.MasterTimeSource.ElapsedVirtualTime.TotalSeconds

def _redge_push(event):
    global _redge_lost
    Monitor.Enter(_redge_gate)
    try:
        if len(_redge_events) < 1024:
            _redge_events.append(event)
        else:
            _redge_lost += 1
    finally:
        Monitor.Exit(_redge_gate)

def _redge_node(radio):
    emulation = EmulationManager.Instance.CurrentEmulation
    found, machine = emulation.TryGetMachineForPeripheral(radio)
    if found:
        found, name = emulation.TryGetMachineName(machine)
        if found:
            return name
    return 'unknown'

def _redge_tx(medium, sender, packet):
    _redge_push(dict(time=_redge_time(), kind='tx', node=_redge_node(sender),
                     bytes=len(packet), hex=''.join('%02x' % b for b in packet)))

def _redge_rx(medium, sender, receiver, packet):
    _redge_push(dict(time=_redge_time(), kind='rx', node=_redge_node(receiver),
                     peer=_redge_node(sender), bytes=len(packet),
                     text='Delivered to the radio by the Renode medium'))

def mc_redge_radio(medium):
    medium.FrameProcessed += _redge_tx
    medium.FrameTransmitted += _redge_rx
    EmulationManager.Instance.CurrentEmulation.MasterTimeSource.AdvanceImmediately = True

def mc_redge_uart(port, node):
    try:
        uart = clr.Convert(self.Machine[port], IUART)
    except Exception:
        _redge_push(dict(time=_redge_time(), kind='note', node=node,
                         text='UART unavailable: ' + port))
        return
    line = []
    def receive(b):
        if b == 10 or len(line) >= 1024:
            _redge_push(dict(time=_redge_time(), kind='uart', node=node,
                             text=''.join(line).rstrip('\r')))
            del line[:]
        if b != 10:
            line.append(chr(b))
    uart.CharReceived += receive

def mc_redge_drain():
    global _redge_events, _redge_lost
    Monitor.Enter(_redge_gate)
    try:
        events, dropped = _redge_events, _redge_lost
        _redge_events, _redge_lost = [], 0
    finally:
        Monitor.Exit(_redge_gate)
    for event in events:
        print 'REDGE_LIVE ' + json.dumps(event, ensure_ascii=True, separators=(',', ':'))
    now = EmulationManager.Instance.CurrentEmulation.MasterTimeSource.ElapsedVirtualTime.TotalSeconds
    print 'REDGE_TIME %.9f %d' % (now, dropped)

