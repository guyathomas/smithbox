using System.Collections;
using System.Reflection;
using Havok;
using Havok.Files;
using Smithbox.Parity;
using StudioCore.Editors.Common;
using StudioCore.Editors.HavokEditor;

namespace Smithbox.ParityApp.HavokRobust;

public sealed class HavokRobust : IFixtureGenerator
{
    public string Crate => "ed-havok";

    public void Generate(Fixtures fixtures)
    {
        var set = HavokFile.ClassSetFor(HavokProfile.ER);
        object New(string name) => set.Instantiate(set.Registry.GetType(name)).Object;
        var array = New("hkbStateMachine::TransitionInfoArray");
        var transitions = array.GetType().GetField("m_transitions");
        var list = (IList)transitions.GetValue(array);
        list.Clear();
        var type = list.GetType().GetGenericArguments()[0];
        var ev = type.GetField("m_eventId");
        for (var i = 0; i < 5; i++)
        {
            var t = New("hkbStateMachine::TransitionInfo");
            ev.SetValue(t, i);
            list.Add(t);
        }
        string Events() => string.Join(", ", list.Cast<object>().Select(t => ev.GetValue(t)));

        // One action manager for each view, as HavokEditorView has
        ActionManager view0 = new(), view1 = new();
        view0.ExecuteAction(new HavokChangeField(null, ev, list[3], 99));
        view1.ExecuteAction(new HavokRemoveListEntry(null, transitions, array, 0));
        Console.WriteLine("set 3 to 99, view 1 removed 0: " + Events());
        view0.UndoAction();
        Console.WriteLine("undo in view 0: " + Events());
        view1.UndoAction();
        Console.WriteLine("undo in view 1: " + Events());
        view0.RedoAction();
        Console.WriteLine("redo in view 0: " + Events());

        while (list.Count > 2) list.RemoveAt(2);
        (view0, view1) = (new(), new());
        var added = New("hkbStateMachine::TransitionInfo");
        ev.SetValue(added, 7);
        view0.ExecuteAction(new HavokAddListEntry(null, transitions, array, added, 2));
        view1.ExecuteAction(new HavokChangeField(null, ev, list[2], 50));
        view0.UndoAction();
        view0.RedoAction();
        Console.WriteLine("view 0 adds 7, view 1 makes it 50, view 0 undoes and redoes: " + Events());
        view0.UndoAction();
        view1.UndoAction();
        Console.WriteLine("view 0 undoes, then view 1: " + Events() + "; view 1 can undo more: " + view1.CanUndo());
    }
}
