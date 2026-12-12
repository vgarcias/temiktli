<%@ Page Language="C#" AutoEventWireup="true" CodeBehind="Pedidos.aspx.cs" Inherits="Sitio.Pedidos" %>
<h2>Pedidos</h2>
<asp:GridView ID="Pedidos" runat="server" AutoGenerateColumns="false">
    <Columns>
        <asp:BoundField DataField="Numero" HeaderText="Número" />
        <asp:TemplateField HeaderText="Cliente">
            <ItemTemplate>
                <span class="cliente"><%# Eval("Cliente") %></span>
                <a href='<%# "Pedido.aspx?id=" + Eval("Numero") %>'>Ver</a>
            </ItemTemplate>
        </asp:TemplateField>
    </Columns>
</asp:GridView>
